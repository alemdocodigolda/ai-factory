#[test]
fn team_usage_explains_the_two_goal_sources() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_factory"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        text.lines()
            .any(|line| line.starts_with("factory run --project <dir>")
                && line.contains("--issue <number>")
                && line.contains("<goal>")
                && line.contains("--accept <test>")
                && line.contains("--file <src>"))
    );
}

#[test]
fn rejects_missing_or_malformed_issue_instead_of_dispatching_a_text_goal() {
    for suffix in [
        vec![" "],
        vec!["--issue"],
        vec!["--issue", "0"],
        vec!["--issue", "+1"],
        vec!["--issue", "-1"],
        vec!["--issue", "0002"],
        vec!["--issue", "1", "extra"],
        vec!["--issue", "a/b"],
        vec!["--issue", "2147483648"],
    ] {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_factory"))
            .args([
                "run",
                "--project",
                "missing",
                "--preset",
                "default",
                "--accept",
                "probe.rs",
                "--file",
                "src/main.rs",
            ])
            .args(&suffix)
            .env("PATH", "/nonexistent")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{suffix:?}");
    }
}

use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, process::Command};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("factory-issue-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let fixture = Self(dir);
        for folder in ["src", "tests", "bin"] {
            fs::create_dir(fixture.0.join(folder)).unwrap();
        }
        for file in ["Cargo.toml", "Cargo.lock", "src/main.rs", "probe.rs"] {
            fs::write(fixture.0.join(file), "test").unwrap();
        }
        fixture.script(
            "git",
            r#"
case "$*" in
    "rev-parse --show-prefix") printf %s "$PREFIX";;
    "status --porcelain --untracked-files=no") printf %s "$DIRTY";;
    "ls-files --others -- src tests") printf %s "$EXTRA";;
    "rev-parse HEAD") echo abc;;
    "remote get-url --all origin") echo https://github.com/Team/example.git;;
    *) exit 7;;
esac"#,
        );
        fixture.script("gh",r#"
case "$*" in
  *'api --hostname github.com graphql'*'issue(number:$number)'*'owner=Team'*'name=example'*'number=81'*'select(.issue.state == "OPEN")'*) ;;
  *) exit 2;;
esac
test "$REPLY" != unavailable || exit 1
printf %s "$REPLY""#);
        fixture
    }

    fn script(&self, name: &str, body: &str) {
        let path = self.0.join("bin").join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    fn run(&self, key: &str, value: &str) -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_factory"))
            .current_dir(&self.0)
            .args([
                "run",
                "--project",
                ".",
                "--preset",
                "default",
                "--accept",
                "probe.rs",
                "--file",
                "src/main.rs",
                "--issue",
                "81",
            ])
            .env_clear()
            .envs(std::env::vars_os().filter(|(k, _)| k == "LLVM_PROFILE_FILE"))
            .env("PATH", self.0.join("bin"))
            .env("TMPDIR", std::env::temp_dir())
            .env("REPLY", "Team/example\nmain\nabc\n81\nPrivate goal")
            .env(key, value)
            .output()
            .unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
#[test]
fn issue_preflight_blocks_drift_and_binds_an_open_issue_before_baseline_checks() {
    let root = Fixture::new();
    for (field, invalid) in [
        ("PREFIX", "sub/"),
        ("DIRTY", "M tracked"),
        ("EXTRA", "src/extra.rs"),
        ("REPLY", "unavailable"),
        ("REPLY", ""),
        ("REPLY", "Team/example\nmain\nold\n81\ngoal"),
    ] {
        let out = root.run(field, invalid);
        assert_eq!(out.status.code(), Some(1));
        assert!(!root.0.join(".factory").exists(), "{field}");
    }
    // An invalid manifest must fail before provider dispatch, even with a valid issue.
    let out = root.run("DIRTY", "");
    assert_eq!(out.status.code(), Some(1));
    let runs = root.0.join(".factory");
    let mut dirs = fs::read_dir(runs)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir());
    let run = dirs.next().unwrap();
    assert!(dirs.next().is_none());
    let report = fs::read_to_string(run.join("report.txt")).unwrap();
    assert!(
        report
            .contains("issue=81\nrepository=Team/example\nbranch=main\nrevision=abc\ngoal_sha256=")
    );
    assert!(report.contains("file=src/main.rs\n"));
    assert!(report.ends_with("state=failed\n"));
    assert!(!report.contains("Private goal") && !report.contains("dispatch="));
}
