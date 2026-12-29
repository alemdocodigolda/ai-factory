// Compile as a host test so the CLI can enter the normal macOS sandbox.
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, process::Command};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

impl Fixture {
    fn new() -> Self {
        let out = Command::new("/usr/bin/mktemp").arg("-d").output().unwrap();
        assert!(out.status.success());
        let root = fs::canonicalize(String::from_utf8(out.stdout).unwrap().trim()).unwrap();
        for dir in ["src", "tests", "bin", ".metrics", "tools"] {
            fs::create_dir(root.join(dir)).unwrap();
        }
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname='limits'\nversion='1.0.0'\nedition='2024'\n[workspace]\n",
        )
        .unwrap();
        fs::write(
            root.join("Cargo.lock"),
            "version = 4\n[[package]]\nname = \"limits\"\nversion = \"1.0.0\"\n",
        )
        .unwrap();
        fs::write(
            root.join("src/lib.rs"),
            "pub fn starts(ms:u32)->bool { ms <= 3000 }\n",
        )
        .unwrap();
        fs::write(
            root.join("tests/check.rs"),
            "#[test] fn early() { assert!(limits::starts(10)); }",
        )
        .unwrap();
        fs::write(
            root.join("independent.rs"),
            "#[test] fn exact() { assert!(limits::starts(2000)); assert!(!limits::starts(2001)); }",
        )
        .unwrap();
        fs::write(
            root.join("quality.toml"),
            "[build]\nrustc = '/usr/bin/false'\n",
        )
        .unwrap();
        fs::write(root.join(".metrics/crap.edn"), "PRIVATE_STALE").unwrap();
        fs::write(
            root.join("crapper.py"),
            "raise RuntimeError('PRIVATE_PROJECT')",
        )
        .unwrap();
        for (name, answer) in [
            (
                "codex",
                "EDIT src/lib.rs\npub fn starts(ms:u32)->bool { ms <= 3000 }\nWITH\npub fn starts(ms:u32)->bool { ms <= 2000 }\nEND EDIT",
            ),
            ("claude", "APPROVE"),
        ] {
            client(
                &root,
                name,
                &format!("/bin/cat >/dev/null\nprintf '%s' '{answer}'"),
            );
        }
        Self(root)
    }
    fn command(&self, home: &std::path::Path) -> Command {
        self.factory(home, "run")
    }
    fn factory(&self, home: &std::path::Path, name: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_factory"));
        command
            .current_dir(&self.0)
            .env_clear()
            .envs(std::env::vars_os().filter(|(k, _)| k == "LLVM_PROFILE_FILE"))
            .env("PYTHONPATH", &self.0)
            .env("PATH", self.0.join("bin"))
            .env("HOME", home)
            .env("FACTORY_CONFIG_DIR", self.0.join("no-setup"))
            .args([name, "--project", ".", "--preset", "default"]);
        command
    }
    fn run(&self, home: &std::path::Path) -> String {
        let output = self
            .command(home)
            .args([
                "--accept",
                "independent.rs",
                "--file",
                "src/lib.rs",
                "limit",
            ])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let dir = fs::read_dir(self.0.join(".factory"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.is_dir())
            .unwrap();
        let report = fs::read_to_string(dir.join("report.txt")).unwrap();
        assert_eq!(
            fs::read_to_string(self.0.join(".metrics/crap.edn")).unwrap(),
            "PRIVATE_STALE"
        );
        assert_eq!(
            fs::read(self.0.join("src/lib.rs")).unwrap(),
            fs::read(dir.join("base/src/lib.rs")).unwrap()
        );
        assert_eq!(
            fs::read_to_string(dir.join("candidate/src/lib.rs")).unwrap(),
            "pub fn starts(ms:u32)->bool { ms <= 2000 }\n"
        );
        assert!(!report.contains("PRIVATE") && !report.contains("pub fn"));
        report
    }
}

fn client(root: &std::path::Path, name: &str, script: &str) {
    let path = root.join("bin").join(name);
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn a_new_file_is_reviewed_after_one_retry_fixes_a_real_compiler_error() {
    let fixture = Fixture::new();
    // The second reply depends on the compiler error reaching the engineer.
    client(
        &fixture.0,
        "codex",
        r#"case "$(/bin/cat)" in
*'Your previous reply was refused.'*'src/lib.rs:2:'*'error[E0425]'*) name=allows ;;
*) name=missing ;;
esac
printf 'EDIT src/lib.rs\npub fn starts(ms:u32)->bool { ms <= 3000 }\nWITH\nmod limit;\npub fn starts(ms:u32)->bool { limit::%s(ms) }\nEND EDIT\nCREATE src/limit.rs\npub fn allows(ms:u32)->bool { ms <= 2000 }\nEND EDIT' "$name""#,
    );
    let output = fixture
        .command(&std::env::home_dir().unwrap())
        .args(["--retry", "--accept", "independent.rs"])
        .args(["--file", "src/lib.rs", "--create", "src/limit.rs", "limit"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let mut runs = fs::read_dir(fixture.0.join(".factory"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .collect::<Vec<_>>();
    assert_eq!(runs.len(), 2);
    runs.sort_by_key(|dir| !dir.join("failure.txt").exists());
    let text = |dir: &PathBuf, name: &str| fs::read_to_string(dir.join(name)).unwrap();
    let error = text(&runs[0], "failure.txt");
    assert!(error.starts_with("src/lib.rs:2:") && error.contains("error[E0425]"));
    assert!(!error.contains("pub fn") && !error.contains("/private/"));
    assert!(text(&runs[0], "report.txt").ends_with("state=failed\n"));
    let report = text(&runs[1], "report.txt");
    let first = runs[0].file_name().unwrap().to_str().unwrap();
    assert!(report.contains(&format!("retry_of={first}\n")));
    assert!(report.contains("quality=passed\n"), "{report}");
    assert!(report.contains("quality_functions=2\n"), "{report}");
    assert!(report.ends_with("state=review_required\n"));
    let patch = text(&runs[1], "change.patch");
    assert!(patch.contains("--- /dev/null") && patch.contains("+++ b/src/limit.rs"));
    let applied = Command::new("/usr/bin/git")
        .current_dir(runs[1].join("base"))
        .args(["apply", "--unsafe-paths", "../change.patch"])
        .output()
        .unwrap();
    assert!(applied.status.success(), "{applied:?}");
    assert_eq!(
        text(&runs[1], "base/src/limit.rs"),
        text(&runs[1], "candidate/src/limit.rs")
    );
    assert!(!fixture.0.join("src/limit.rs").exists());
}

#[test]
fn a_chain_keeps_earlier_parts_working_and_resumes_without_new_calls() {
    let fixture = Fixture::new();
    let home = std::env::home_dir().unwrap();
    // Part 2 first undoes part 1. Only the retry keeps both limits.
    client(
        &fixture.0,
        "codex",
        r#"echo call >> "${0%/bin/codex}/calls"
case "$(/bin/cat)" in
*'This is part 1 of 2'*) old='ms <= 3000' new='ms <= 2000' ;;
*'Your previous reply was refused.'*) old='ms <= 2000' new='ms > 0 && ms <= 2000' ;;
*) old='ms <= 2000' new='ms > 0' ;;
esac
printf 'EDIT src/lib.rs\npub fn starts(ms:u32)->bool { %s }\nWITH\npub fn starts(ms:u32)->bool { %s }\nEND EDIT' "$old" "$new""#,
    );
    let late = "assert!(!limits::starts(2001));";
    let zero = "assert!(!limits::starts(0));";
    for (name, body) in [
        ("late.rs", late.to_string()),
        ("zero.rs", zero.to_string()),
        (
            "whole.rs",
            format!("{late}{zero}assert!(limits::starts(1));assert!(limits::starts(2000));"),
        ),
    ] {
        let test = format!("#[test] fn limit() {{ {body} }}");
        fs::write(fixture.0.join(name), test).unwrap();
    }
    fs::write(
        fixture.0.join("plan.txt"),
        "goal=Limit when a start is valid\ntest=whole.rs\nCA-01=Late starts are refused\nCA-02=Zero is refused\n\nPART 01\ngoal=Refuse starts after 2000 ms\ncovers=CA-01\nedit=src/lib.rs\ntest=late.rs\ncontract=Starts after 2000 ms are refused.\n\nPART 02\ngoal=Refuse zero\ncovers=CA-02\nafter=01\nedit=src/lib.rs\ntest=zero.rs\ncontract=Zero is refused.\n",
    )
    .unwrap();
    let chain = |extra: &[&str]| {
        let mut command = fixture.factory(&home, "chain");
        let output = command.args(["--plan", "plan.txt"]).args(extra).output();
        let output = output.unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let review = chain(&[]);
    assert!(review.contains("parts=2 max_calls=9\n"), "{review}");
    assert!(!fixture.0.join("calls").exists());
    let digest = review.trim_end().rsplit_once("review_sha256=").unwrap().1;
    let calls = || fs::read_to_string(fixture.0.join("calls")).unwrap();
    chain(&["--approve", digest]);
    assert_eq!(calls().lines().count(), 3);
    chain(&["--approve", digest]);
    assert_eq!(calls().lines().count(), 3);
    let run = fs::read_dir(fixture.0.join(".factory"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.join("report.txt").is_file())
        .unwrap();
    let report = fs::read_to_string(run.join("report.txt")).unwrap();
    assert!(report.contains("quality=passed\n"), "{report}");
    assert!(report.ends_with("state=review_required\n"));
    let patch = fs::read_to_string(run.join("change.patch")).unwrap();
    assert!(patch.contains("+pub fn starts(ms:u32)->bool { ms > 0 && ms <= 2000 }"));
    assert!(!patch.contains("factory_part"));
}

#[test]
fn rust_quality_uses_only_current_evidence() {
    let report = Fixture::new().run(&std::env::home_dir().unwrap());
    for line in [
        "quality=passed",
        "quality_functions=1",
        "quality_crap_max=1",
        "quality_coverage=100",
        "quality_duplicates=0",
        "quality_executed=1",
        "quality_killed=1",
        "quality_survived=0",
        "quality_uncovered=0",
    ] {
        assert!(
            report.lines().any(|s| s == line),
            "{line} missing\n{report}"
        );
    }
}
#[test]
fn missing_tools_do_not_reuse_checkout_evidence() {
    let fixture = Fixture::new();
    let report = fixture.run(&fixture.0);
    assert!(report.contains("quality=unavailable\n"));
    assert!(!report.contains("quality=passed"));
}

#[test]
fn existing_duplicate_and_surviving_mutation_require_review() {
    let fixture = Fixture::new();
    fs::write(
        fixture.0.join("src/other.rs"),
        "pub fn starts(ms:u32)->bool { ms <= 2000 }\n",
    )
    .unwrap();
    fs::write(
        fixture.0.join("independent.rs"),
        "#[test] fn late(){ assert!(!limits::starts(2500)); }",
    )
    .unwrap();
    let report = fixture.run(&std::env::home_dir().unwrap());
    assert!(report.contains("quality=review\n"), "{report}");
    assert!(report.contains("quality_duplicates=1\n"), "{report}");
    assert!(report.contains("quality_survived=1\n"), "{report}");
}
