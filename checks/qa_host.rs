// Compile as a separate host test so that replay can enter the normal macOS sandbox.
include!("../tests/planning.rs");
mod selection_host;

fn node_project(p: &Project) {
    fs::write(p.0.join("package.json"), "{}").unwrap();
    let node = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|p| p.join("node"))
        .find(|p| p.is_file())
        .expect("Node is required on PATH");
    std::os::unix::fs::symlink(node, p.0.join("bin/node")).unwrap();
    fs::write(
        p.0.join("tests/suite.test.mjs"),
        "import test from 'node:test'; test('one',()=>{}); test('two',()=>{});",
    )
    .unwrap();
}

fn manual_node(p: &Project, test: &str) {
    node_project(p);
    fs::write(p.0.join("manual.mjs"), test).unwrap();
    let run = p
        .cli()
        .args([
            "run",
            "--project",
            ".",
            "--preset",
            "default",
            "--accept",
            "manual.mjs",
            "--file",
            "src/a.mjs",
            "manual",
        ])
        .output()
        .unwrap();
    assert!(run.status.success(), "{run:?}");
    let report = p.only_attempt().join("report.txt");
    assert!(read(&report).contains("base_passed=2\nbase_satisfied=true"));
    assert!(read(&report).ends_with("state=already_satisfied\n"));
    assert!(!p.0.join("calls").exists());
}

fn rust_project(p: &Project) {
    fs::write(
        p.0.join("Cargo.toml"),
        "[package]\nname='probe'\nversion='1.0.0'\nedition='2024'\n[workspace]\n",
    )
    .unwrap();
    fs::write(
        p.0.join("Cargo.lock"),
        "version = 4\n[[package]]\nname = \"probe\"\nversion = \"1.0.0\"\n",
    )
    .unwrap();
}

fn host_case(profile: &str, file: &str, source: &str, test: &str, broken: &str) {
    let p = Project::new();
    fs::write(p.0.join(file), source).unwrap();
    let goal = "Check boundary\n## Acceptance\n- CA-01 · Reject late startup";
    if profile == "rust" {
        rust_project(&p);
    } else {
        manual_node(&p, test);
    }
    let out = p
        .plan(profile, FULL)
        .env("GOAL", goal)
        .env("CLAUDE", format!("APPROVE\n{file}"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let plan = &p.plans()[0];
    let dir = plan.parent().unwrap();
    let qa = p
        .stage("qa", FULL, dir)
        .env("GOAL", goal)
        .env("CODEX", format!("ACCEPTANCE\n{test}"))
        .args(["--approve", &digest(plan)])
        .output()
        .unwrap();
    assert!(qa.status.success(), "{qa:?}");
    let review = digest(&dir.join("review.txt"));
    let case = dir.join("case.txt");
    for (change, code, status) in [
        (source.trim_end().replace("2000", "3000"), 0, "verified"),
        (source.trim_end().replace("2000", "2100"), 1, "insufficient"),
        (broken.to_string(), 1, "inconclusive"),
    ] {
        let sheet = format!(
            "review_sha256={review}\nCASE CA-01\ninput=2500 ms\nassertion=4\nexpected=failed startup\nFILE {file}\n{change}\nEND FILE\n"
        );
        fs::write(&case, sheet).unwrap();
        let out = p
            .verify(dir, &review, &digest(&case))
            .env("GOAL", goal)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code), "{out:?}");
        let summary = String::from_utf8(out.stdout).unwrap();
        assert!(summary.ends_with(&format!("CA-01={status}\n")), "{summary}");
        assert!(!summary.contains("PRIVATE"));
        assert!(out.stderr.is_empty());
    }
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\n");
    assert_eq!(read(p.0.join(file)), source);
}

#[test]
fn host_qa_deadline_in_rust_and_node() {
    host_case(
        "rust",
        "src/lib.rs",
        "pub fn starts(ms:u32)->bool { ms <= 2000 }\n",
        "#[test]\nfn deadline() {\n    println!(\"PRIVATE\");\n    assert!(!probe::starts(2500));\n}",
        "PRIVATE invalid Rust",
    );
    host_case(
        "node",
        "src/a.mjs",
        "export const starts = ms => ms <= 2000;\n",
        "import test from 'node:test';\nimport assert from 'node:assert/strict';\nimport {starts} from '../src/a.mjs';\ntest('deadline', () => assert.equal(starts(2500), false));",
        "export const starts = () => { throw Error('PRIVATE'); };",
    );
}

fn local_deadline(profile: &str, file: &str, reference: &str, test: &str) {
    use local::verify::{DEADLINE, check, offline, prepare};
    let p = local::repo();
    if profile == "rust" {
        rust_project(&p);
    } else {
        node_project(&p);
    }
    local::git(&p, &["add", "tests"]);
    local::git(&p, &["commit", "-qam", "profile"]);
    let dir = prepare(&p, profile, file, DEADLINE, test);
    let index = digest(&p.0.join(".git/index"));
    let before = local::git(&p, &["rev-parse", "HEAD"]);
    let sheet = |first: &str, second: &str, line: usize| {
        format!(
            "FILE {file}\n{reference}\nEND FILE\nCASE CA-01\ninput=2500 ms\nassertion={line}\nexpected=false\nFILE {file}\n{first}\nEND FILE\nCASE CA-02\ninput=2000 ms\nassertion=6\nexpected=true\nFILE {file}\n{second}\nEND FILE\n"
        )
    };
    let late = reference.replace("2000", "3000");
    let early = reference.replace("2000", "1000");
    let valid = sheet(&late, &early, 5);
    check(&p, &dir, &valid, 0, "CA-01=verified\nCA-02=verified\n");
    check(
        &p,
        &dir,
        valid.split_once("CASE CA-02").unwrap().0,
        1,
        "CA-01=verified\nCA-02=unverified\n",
    );
    check(
        &p,
        &dir,
        &valid.replace("CA-02", "CA-99"),
        1,
        "CA-01=verified\nCA-02=unverified\nunknown=unverified\n",
    );
    check(
        &p,
        &dir,
        &sheet(&late, &early, 6),
        1,
        "CA-01=inconclusive\nCA-02=verified\n",
    );
    check(
        &p,
        &dir,
        &sheet(
            &reference.replace("2000", "2100"),
            "PRIVATE invalid source",
            5,
        ),
        1,
        "CA-01=insufficient\nCA-02=inconclusive\n",
    );
    offline(&p);
    assert_eq!(read(p.0.join(local::TASK)), DEADLINE);
    assert_eq!(local::git(&p, &["rev-parse", "HEAD"]), before);
    assert_eq!(digest(&p.0.join(".git/index")), index);
    assert_eq!(
        local::git(&p, &["status", "--porcelain", "--untracked-files=no"]),
        ""
    );
}

#[test]
fn host_qa_local_criteria_in_rust_and_node() {
    local_deadline(
        "rust",
        "src/lib.rs",
        "pub fn starts(ms:u32)->bool { ms <= 2000 }",
        "#[test]\nfn deadline() {\n    println!(\"PRIVATE\");\n    // CA-66\n    assert!(!probe::starts(2500));\n    assert!(probe::starts(2000));\n}",
    );
    local_deadline(
        "node",
        "src/a.mjs",
        "export const starts = ms => ms <= 2000;",
        "import test from 'node:test';\nimport assert from 'node:assert/strict';\nimport {starts} from '../src/a.mjs';\ntest('CA-66 PRIVATE', () => {\n  assert.equal(starts(2500), false);\n  assert.equal(starts(2000), true);\n});",
    );
}
