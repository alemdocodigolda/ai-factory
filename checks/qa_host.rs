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

fn skills_for(p: &Project, dir: &Path, plan: Option<&Path>) -> String {
    let mut cli = p.cli();
    cli.args(["skills", "evidence", "--project", ".", "--attempt"])
        .arg(dir.file_name().unwrap());
    if let Some(plan) = plan {
        cli.arg("--plan").arg(plan.file_name().unwrap());
    }
    selection::result(&mut cli, 0)
}

fn host_case(profile: &str, file: &str, source: &str, test: &str, broken: &str) {
    let p = Project::new();
    fs::write(p.0.join(file), source).unwrap();
    let goal = "Regression test: Check boundary\n## Acceptance\n- CA-01 · Reject late startup";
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
    let planners = skills_for(&p, dir, None);
    assert_eq!(planners.matches("calls=1 skill=-").count(), 2);
    for worker in ["codex", "claude"] {
        let prompt = read(p.0.join(worker));
        assert!(!prompt.contains(source.trim()) && !prompt.contains("PRIVATE_CONTENT"));
    }
    let qa = p
        .stage("qa", FULL, dir)
        .env("GOAL", goal)
        .env("CODEX", format!("ACCEPTANCE\n{test}"))
        .args(["--approve", &digest(plan)])
        .output()
        .unwrap();
    assert!(qa.status.success(), "{qa:?}");
    let trace = fs::read_dir(dir)
        .unwrap()
        .flatten()
        .find(|f| f.file_name().to_string_lossy().starts_with("qa-factory."))
        .unwrap();
    let rows = read(trace.path());
    let attempt = rows.lines().next().unwrap().split('\t').nth(2).unwrap();
    let proof = skills_for(&p, Path::new(attempt), Some(dir));
    assert_eq!(proof.matches("calls=1").count(), 1);
    assert!(proof.contains("role=qa ") && proof.contains("skill=pstack/tdd "));
    assert!(proof.contains("reason=task") && proof.contains("skill=ub-mode "));
    assert!(!proof.contains("skill=ponytail"));
    let prompt = read(p.0.join("codex"));
    for term in [
        "observable failing test",
        "adjacent cases",
        "concrete input",
    ] {
        assert_eq!(prompt.matches(term).count(), 1, "{term}");
    }
    assert_eq!(
        read(dir.join(if profile == "rust" {
            "acceptance.rs"
        } else {
            "acceptance.test.mjs"
        })),
        test
    );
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
            .cli()
            .env("GOAL", goal)
            .args(["qa", "verify", "--project", ".", "--plan"])
            .arg(dir.file_name().unwrap())
            .args(["--approve", &review, "--case"])
            .arg(&case)
            .args(["--approve-case", &digest(&case)])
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
