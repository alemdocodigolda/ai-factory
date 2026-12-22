use super::*;

pub(crate) const TASK: &str = ".factory/tasks/count.txt";
pub(crate) const CONTENT: &str = "title=Count\ngoal=Allow counting\nCA-01=Return one\n";
pub(crate) const SOURCE: &str = "src/a.mjs";

pub(crate) fn git(p: &Project, args: &[&str]) -> String {
    let output = Command::new("/usr/bin/git")
        .current_dir(&p.0)
        .env_clear()
        .env("HOME", &p.0)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_DATE", "2024-01-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2024-01-01T00:00:00Z")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.test"])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?} {output:?}");
    String::from_utf8(output.stdout).unwrap().trim_end().into()
}

pub(crate) fn setup(p: &Project) {
    fs::create_dir_all(p.0.join(".factory/tasks")).unwrap();
    fs::write(p.0.join(TASK), CONTENT).unwrap();
    fs::set_permissions(p.0.join(TASK), fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(
        p.0.join("team"),
        "engineer dev codex\nsecurity audit claude\nreviewer final claude\n",
    )
    .unwrap();
    p.stub(
        "git",
        r#"case "$1" in
rev-parse|config|ls-files|status) exec /usr/bin/git "$@" ;;
*) echo "$*" >> github; exit 1 ;;
esac"#,
    );
    p.stub("gh", r#"echo gh >> "$HOME/github"; exit 1"#);
    git(p, &["init", "-q", "-b", "main"]);
    git(
        p,
        &[
            "add",
            "src",
            "tests",
            "package.json",
            "Cargo.toml",
            "Cargo.lock",
        ],
    );
    git(p, &["commit", "-qm", "base"]);
    assert_eq!(git(p, &["remote"]), "");
}

pub(crate) fn local(file: &'static str, test: &'static str) -> Vec<&'static str> {
    let mut args = stage("run", "3");
    args.splice(12..14, ["--require-security"]);
    args.extend([
        "--team",
        "team",
        "--accept",
        test,
        "--file",
        file,
        "--local-task",
        "count",
    ]);
    args
}

fn example() -> Project {
    let p = Project::new();
    fs::write(p.0.join("case.mjs"), "PRIVATE_TEST").unwrap();
    setup(&p);
    p
}

#[test]
fn preview_binds_task_project_inputs_and_head_without_github_or_workers() {
    let p = example();
    let args = local(SOURCE, "case.mjs");
    let out = result(p.cli().arg("preview").args(&args), 0);
    for marker in [
        "proposed=3 max_calls=3",
        "role=engineer worker=dev adapter=codex destination=codex@OpenAI",
        "role=security worker=audit adapter=claude destination=claude@Anthropic",
        "role=reviewer worker=final adapter=claude destination=claude@Anthropic",
    ] {
        assert!(out.contains(marker), "{out}");
    }
    let hash = value(&out, "selection_sha256=");
    assert_eq!(hash, preview(&p, &args));
    let other = example();
    assert_eq!(
        git(&p, &["rev-parse", "HEAD"]),
        git(&other, &["rev-parse", "HEAD"])
    );
    result(&mut command(&other, hash, &args), 1);
    for name in [TASK, "case.mjs", "team"] {
        let path = p.0.join(name);
        let before = read(&path);
        let change = match name {
            "team" => before.replace("dev", "other"),
            TASK => before.replace("one", "two"),
            _ => format!("{before}changed"),
        };
        fs::write(&path, change).unwrap();
        assert_ne!(hash, preview(&p, &args));
        result(&mut command(&p, hash, &args), 1);
        fs::write(&path, before).unwrap();
    }
    let mut different = args.clone();
    *different.iter_mut().find(|f| **f == SOURCE).unwrap() = "src/b.mjs";
    result(&mut command(&p, hash, &different), 1);
    git(&p, &["commit", "--allow-empty", "-qm", "next"]);
    assert_ne!(hash, preview(&p, &args));
    result(&mut command(&p, hash, &args), 1);
    for repo in [p, other] {
        assert_eq!(fs::read_dir(repo.0.join(".factory")).unwrap().count(), 1);
        for marker in ["calls", "github"] {
            assert!(!repo.0.join(marker).exists());
        }
    }
}

#[test]
fn requires_approval_one_task_and_a_permitted_team() {
    let p = example();
    let args = local(SOURCE, "case.mjs");
    result(p.cli().arg("run").args(&args[14..]), 1);
    for (index, replacement) in [
        (6, "2"),
        (10, "codex@OpenAI"),
        (19, SOURCE),
        (23, "../count"),
    ] {
        let mut invalid = args.clone();
        invalid[index] = replacement;
        result(p.cli().arg("preview").args(invalid), 1);
    }
    let mut missing = args.clone();
    missing.splice(16..18, ["--preset", "default"]);
    result(p.cli().arg("preview").args(missing), 1);
    let mut issue = args.clone();
    issue.splice(12..12, ["--issue-file", "issue.txt"]);
    result(p.cli().arg("preview").args(issue), 1);
    assert!(!p.0.join("calls").exists() && !p.0.join("github").exists());
    assert_eq!(fs::read_dir(p.0.join(".factory")).unwrap().count(), 1);
}

#[test]
fn preview_keeps_the_case_private_across_different_line_endings() {
    let p = Project::new();
    let source = "src/probe.mjs";
    let case = "import test from 'node:test'; test('private', () => {});";
    fs::write(p.0.join(source), format!("{case}\n")).unwrap();
    setup(&p);
    let args = local(source, "case.mjs");
    for ending in ["", "\r\n"] {
        fs::write(p.0.join("case.mjs"), format!("{case}{ending}")).unwrap();
        result(p.cli().arg("preview").args(&args), 1);
    }
    assert!(!p.0.join("calls").exists() && !p.0.join("github").exists());
    assert_eq!(fs::read_dir(p.0.join(".factory")).unwrap().count(), 1);
}
