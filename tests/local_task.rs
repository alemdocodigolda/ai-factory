use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::PathBuf,
    process::Command,
};

const TASK: &str = ".factory/tasks/81.txt";
const CONTENT: &str =
    "title=Count\ngoal=Print $(/usr/bin/touch unexpected)\nCA-01=Two names\nCA-02=Ignore blanks\n";

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn result(cmd: &mut Command, code: i32) -> String {
    let output = cmd.output().unwrap();
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    let out = String::from_utf8(output.stdout).unwrap();
    let err = String::from_utf8(output.stderr).unwrap();
    if code == 0 {
        assert!(err.is_empty(), "{err}");
        out
    } else {
        assert!(out.is_empty() && !err.contains("touch unexpected"));
        err
    }
}

impl Repo {
    fn new() -> Self {
        let path = result(
            Command::new("/usr/bin/mktemp")
                .arg("-d")
                .arg(std::env::temp_dir().join("local-task.XXXXXXXX")),
            0,
        );
        let repo = Self(fs::canonicalize(path.trim()).unwrap());
        for dir in ["src", "tests", "bin", ".factory/tasks"] {
            fs::create_dir_all(repo.0.join(dir)).unwrap();
        }
        for file in [
            "Cargo.toml",
            "Cargo.lock",
            "src/lib.rs",
            "package.json",
            "src/a.mjs",
        ] {
            fs::write(repo.0.join(file), "{}\n").unwrap();
        }
        fs::write(repo.0.join(".gitignore"), "/.factory/\n/tests/extra*\n").unwrap();
        fs::write(repo.0.join(TASK), CONTENT).unwrap();
        fs::set_permissions(repo.0.join(TASK), fs::Permissions::from_mode(0o600)).unwrap();
        for name in ["git", "gh", "codex", "claude"] {
            let path = repo.0.join("bin").join(name);
            let stub = r#"#!/bin/sh
case "$0 $1" in
  */git\ rev-parse|*/git\ status|*/git\ ls-files|*/git\ config) exec /usr/bin/git "$@" ;;
  *) echo "$*" >> "${0%/*}/../unexpected"; exit 1 ;;
esac
"#;
            fs::write(&path, stub).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        repo.git(&["init", "-q", "-b", "main"]);
        repo
    }

    fn git(&self, args: &[&str]) -> String {
        // The macOS git shim may warn about its cache on stderr inside the sandbox.
        let out = Command::new("/usr/bin/git")
            .current_dir(&self.0)
            .env_clear()
            .env("HOME", &self.0)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_DATE", "2024-01-01T00:00:00Z")
            .env("GIT_COMMITTER_DATE", "2024-01-01T00:00:00Z")
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.test"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap().trim_end().into()
    }

    fn committed() -> Self {
        let repo = Self::new();
        repo.git(&[
            "add",
            "src",
            "Cargo.toml",
            "Cargo.lock",
            "package.json",
            ".gitignore",
        ]);
        repo.git(&["commit", "-qm", "base"]);
        repo
    }

    fn command(&self, profile: &str, id: &str) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_factory"));
        cmd.current_dir(&self.0)
            .env_clear()
            .envs(std::env::vars_os().filter(|(k, _)| k == "LLVM_PROFILE_FILE"))
            .env("TMPDIR", std::env::temp_dir())
            .env("PATH", self.0.join("bin"))
            .args([
                "task",
                "check",
                "--project",
                ".",
                "--profile",
                profile,
                "--local-task",
                id,
            ]);
        cmd
    }

    fn check(&self, profile: &str, code: i32) -> String {
        let report = result(&mut self.command(profile, "81"), code);
        assert!(!self.0.join("unexpected").exists());
        report
    }
}

fn field<'a>(report: &'a str, key: &str) -> &'a str {
    report
        .lines()
        .find_map(|line| line.strip_prefix(key))
        .unwrap()
}

#[test]
fn private_task_is_repeatable_offline_and_never_grants_permissions() {
    let repo = Repo::committed();
    let refs = repo.git(&["show-ref"]);
    let index = fs::read(repo.0.join(".git/index")).unwrap();
    repo.git(&["config", "example.clean", "irrelevant"]);
    let first = repo.check("node", 0);
    assert_eq!(first, repo.check("node", 0));
    assert_eq!(field(&first, "local_task="), "local:81");
    assert_eq!(field(&first, "profile="), "Node");
    assert_eq!(field(&first, "revision="), repo.git(&["rev-parse", "HEAD"]));
    let sha = result(
        Command::new("/usr/bin/shasum")
            .current_dir(&repo.0)
            .args(["-a", "256", TASK]),
        0,
    );
    assert_eq!(field(&first, "task_sha256="), &sha[..64]);
    assert_eq!(field(&first, "review_sha256=").len(), 64);
    assert!(
        !first.contains("issue=") && !first.contains("touch unexpected") && !first.contains('/')
    );
    repo.git(&[
        "remote",
        "add",
        "origin",
        "https://github.com/example/tool.git",
    ]);
    assert_eq!(first, repo.check("node", 0));
    let rust = repo.check("rust", 0);
    assert_eq!(field(&rust, "profile="), "Rust");
    assert_ne!(
        field(&rust, "review_sha256="),
        field(&first, "review_sha256=")
    );
    assert_eq!(repo.git(&["show-ref"]), refs);
    assert_eq!(fs::read(repo.0.join(".git/index")).unwrap(), index);
    assert_eq!(fs::read_to_string(repo.0.join(TASK)).unwrap(), CONTENT);
    assert_eq!(fs::read_dir(repo.0.join(".factory")).unwrap().count(), 1);
}

#[test]
fn identity_survives_edits_but_review_is_specific_to_checkout_content_and_head() {
    let a = Repo::committed();
    let b = Repo::committed();
    let original = a.check("node", 0);
    let other = b.check("node", 0);
    assert_eq!(field(&original, "revision="), field(&other, "revision="));
    assert_ne!(
        field(&original, "project_sha256="),
        field(&other, "project_sha256=")
    );
    assert_ne!(
        field(&original, "review_sha256="),
        field(&other, "review_sha256=")
    );
    fs::write(a.0.join(TASK), CONTENT.replace("Two", "Three")).unwrap();
    let edited = a.check("node", 0);
    assert_ne!(
        field(&edited, "task_sha256="),
        field(&original, "task_sha256=")
    );
    a.git(&["commit", "--allow-empty", "-qm", "revision"]);
    let next = a.check("node", 0);
    assert_ne!(field(&next, "revision="), field(&edited, "revision="));
    assert_eq!(field(&next, "task_sha256="), field(&edited, "task_sha256="));
    assert_ne!(
        field(&next, "review_sha256="),
        field(&edited, "review_sha256=")
    );
    for report in [&edited, &next] {
        assert_eq!(field(report, "local_task="), "local:81");
        assert_ne!(
            field(report, "review_sha256="),
            field(&original, "review_sha256=")
        );
    }
}

#[test]
fn requires_local_git_a_commit_and_clean_tracked_and_source_files() {
    let empty = Repo::new();
    assert!(empty.check("rust", 1).contains("commit"));
    assert!(!empty.0.join(".git/index").exists());
    let repo = Repo::committed();
    assert!(result(repo.command("node", "81").env("PATH", "/nonexistent"), 1).contains("Git"));
    let refs = repo.git(&["show-ref"]);
    let index = fs::read(repo.0.join(".git/index")).unwrap();
    for file in ["tests/extra.test.mjs", "src/new.rs"] {
        let path = repo.0.join(file);
        fs::write(&path, "extra").unwrap();
        assert!(repo.check("rust", 1).contains("fontes"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "extra");
        fs::remove_file(path).unwrap();
    }
    fs::write(repo.0.join("src/a.mjs"), "dirty").unwrap();
    assert!(repo.check("node", 1).contains("alterações"));
    assert_eq!(
        fs::read_to_string(repo.0.join("src/a.mjs")).unwrap(),
        "dirty"
    );
    assert_eq!(repo.git(&["show-ref"]), refs);
    assert_eq!(fs::read(repo.0.join(".git/index")).unwrap(), index);
    repo.git(&["add", "src/a.mjs"]);
    assert!(repo.check("node", 1).contains("alterações"));
}

#[test]
fn rejects_a_different_head_during_review() {
    let repo = Repo::committed();
    repo.git(&["commit", "--allow-empty", "-qm", "next"]);
    let git = repo.0.join("bin/git");
    let script = fs::read_to_string(&git).unwrap();
    fs::write(
        &git,
        script.replacen(
            "#!/bin/sh",
            r#"#!/bin/sh
if [ "$*" = "rev-parse HEAD" ]; then
    if [ -e queried ]; then exec /usr/bin/git rev-parse HEAD^; fi
    : >queried
fi"#,
            1,
        ),
    )
    .unwrap();
    assert!(repo.check("rust", 1).contains("HEAD"));
}

#[test]
fn stops_hidden_index_changes_before_trusting_a_clean_status() {
    for flag in ["--assume-unchanged", "--skip-worktree"] {
        let repo = Repo::committed();
        repo.git(&["update-index", flag, "src/a.mjs"]);
        fs::write(repo.0.join("src/a.mjs"), "hidden").unwrap();
        assert_eq!(
            repo.git(&["status", "--porcelain", "--untracked-files=no"]),
            ""
        );
        let index = fs::read(repo.0.join(".git/index")).unwrap();
        assert!(repo.check("node", 1).contains("skip-worktree"));
        assert_eq!(fs::read(repo.0.join(".git/index")).unwrap(), index);
        assert_eq!(
            fs::read_to_string(repo.0.join("src/a.mjs")).unwrap(),
            "hidden"
        );
    }
}

#[test]
fn refuses_external_git_filters_before_status_can_run_one() {
    let repo = Repo::committed();
    fs::write(
        repo.0.join(".git/info/attributes"),
        "*.mjs filter=example\n",
    )
    .unwrap();
    repo.git(&[
        "config",
        "filter.example.clean",
        "echo invoked >unexpected; /bin/cat",
    ]);
    let file = repo.0.join("src/a.mjs");
    fs::write(&file, "ab\n").unwrap();
    fs::File::open(&file)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH)
        .unwrap();
    assert!(repo.check("node", 1).contains("filtros"));
    repo.git(&["config", "--unset", "filter.example.clean"]);
    repo.git(&[
        "config",
        "filter.example.process",
        "echo invoked >unexpected",
    ]);
    assert!(repo.check("node", 1).contains("filtros"));
    assert!(!repo.0.join("unexpected").exists());
}

#[test]
fn rejects_gitlinks_before_status_can_run_another_repository() {
    let repo = Repo::committed();
    let head = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("160000,{head},nested"),
    ]);
    repo.git(&["commit", "-qm", "another repository"]);
    assert!(repo.check("rust", 1).contains("submódulos"));
}

#[test]
fn rejects_a_linked_project_before_reading_its_task() {
    let repo = Repo::committed();
    symlink(&repo.0, repo.0.join("alias")).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_factory"));
    cmd.current_dir(&repo.0).env("PATH", "/nonexistent").args([
        "task",
        "check",
        "--project",
        "alias",
        "--profile",
        "rust",
        "--local-task",
        "81",
    ]);
    assert!(result(&mut cmd, 1).contains("ligações"));
}

#[test]
fn rejects_missing_linked_shared_or_tracked_input() {
    let repo = Repo::committed();
    let file = repo.0.join(TASK);
    let moved = repo.0.join("outside");
    fs::rename(&file, &moved).unwrap();
    assert!(repo.check("rust", 1).contains(".factory/tasks/"));
    symlink(&moved, &file).unwrap();
    assert!(repo.check("rust", 1).contains("ligações"));
    fs::remove_file(&file).unwrap();
    fs::hard_link(&moved, &file).unwrap();
    assert!(repo.check("rust", 1).contains("ligações"));
    fs::remove_file(moved).unwrap();
    let dir = repo.0.join(".factory/tasks");
    let other = repo.0.join("private");
    fs::rename(&dir, &other).unwrap();
    symlink(&other, &dir).unwrap();
    assert!(repo.check("rust", 1).contains("ligações"));
    fs::remove_file(&dir).unwrap();
    fs::rename(other, dir).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
    assert!(repo.check("rust", 1).contains("600"));
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    repo.git(&["add", "-f", TASK]);
    repo.git(&["commit", "-qm", "tracked"]);
    assert!(repo.check("rust", 1).contains("versionado"));
}

#[test]
fn requires_title_goal_and_nonempty_consecutive_criteria_within_the_byte_limit() {
    let repo = Repo::committed();
    let file = repo.0.join(TASK);
    for text in [
        "",
        "title=x\ngoal=y",
        "title= \ngoal=x\nCA-01=a",
        "title=x\ngoal= \nCA-01=a",
        "title=x\ngoal=y\nCA-01= ",
        "title=x\ngoal=y\nCA-01=a\nCA-01=b",
        "title=x\ngoal=y\nCA-01=a\nCA-03=b",
        "title=x\ngoal=y\nCA-01=a\ncommand=touch unexpected",
        "title=x\ngoal=y\nCA-01=a\0b",
    ] {
        fs::write(&file, text).unwrap();
        assert!(repo.check("node", 1).contains("CA-01"), "{text:?}");
    }
    let text = format!("{CONTENT}CA-03={}", "x".repeat(2000 - CONTENT.len() - 6));
    fs::write(&file, &text).unwrap();
    repo.check("node", 0);
    fs::write(&file, text + "x").unwrap();
    assert!(repo.check("node", 1).contains("2000"));
    fs::write(&file, [255]).unwrap();
    assert!(repo.check("node", 1).contains("UTF-8"));
}

#[test]
fn usage_requires_one_explicit_safe_local_selector_and_profile() {
    let repo = Repo::committed();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_factory"));
    let usage = "factory task check --project <dir> --profile rust|node --local-task <id>";
    assert!(result(cmd.arg("--help"), 0).contains(usage));
    for extra in [
        ["--issue", "81"],
        ["--issue-file", TASK],
        ["--local-task", "43"],
    ] {
        assert!(result(repo.command("rust", "81").args(extra), 2).contains(usage));
    }
    assert!(repo.check("other", 2).contains(usage));
    for invalid in [
        "",
        "-x",
        ".",
        "..",
        "../file",
        "42\nissue=42",
        "A",
        &"a".repeat(65),
    ] {
        assert!(
            result(&mut repo.command("rust", invalid), 2).contains(usage),
            "{invalid:?}"
        );
    }
    let id = format!("a-{}", "x".repeat(62));
    fs::rename(
        repo.0.join(TASK),
        repo.0.join(format!(".factory/tasks/{id}.txt")),
    )
    .unwrap();
    let report = result(&mut repo.command("rust", &id), 0);
    assert_eq!(field(&report, "local_task="), format!("local:{id}"));
}

#[test]
fn prevents_mixing_local_tasks_with_github_inputs() {
    let repo = Repo::committed();
    for (args, code) in [
        ("task check --project . --profile node --issue 81", 2),
        // The local selector is valid, but the default team has no planning roles.
        (
            "plan --project . --profile node --preset default --local-task 81",
            1,
        ),
        (
            "plan --project . --profile node --preset default --issue 81 --local-task 81",
            2,
        ),
        (
            "plan --project . --profile node --preset full --local-task 81 --issue 81",
            2,
        ),
    ] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_factory"));
        cmd.current_dir(&repo.0)
            .env("PATH", repo.0.join("bin"))
            .args(args.split_whitespace());
        result(&mut cmd, code);
    }
    assert!(!repo.0.join("unexpected").exists());
}

#[test]
fn checks_the_selected_profile_and_eligible_source_limit() {
    let repo = Repo::committed();
    fs::write(repo.0.join("src/a.mjs"), vec![b'x'; 32769]).unwrap();
    repo.git(&["commit", "-qam", "oversize"]);
    assert!(repo.check("node", 1).contains("Inventário"));
    repo.check("rust", 0);
    fs::remove_dir(repo.0.join("tests")).unwrap();
    assert!(repo.check("rust", 1).contains("perfil"));
}
