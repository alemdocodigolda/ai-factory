use super::{Fixture, RUN, TASK, request};
use std::{
    fs,
    os::unix::{fs::PermissionsExt, fs::symlink},
    process::{Command, Output},
};

const FLAGS: &[&str] = &["--local-branch", "--commit"];

fn project(choice: Option<&str>) -> Fixture {
    let repo = Fixture::local();
    if let Some(action) = choice {
        repo.decide(&request(&repo.panel("en"), action), 0);
    }
    repo.stub(
        "git",
        r#"case "$1" in
    rev-parse|config|ls-files|status|read-tree|apply|hash-object|write-tree|var) ;;
    commit-tree)
        echo commit >> written
        if test -f task-drift; then echo changed >> .factory/tasks/81.txt; fi ;;
    update-ref)
        if ! test -f written; then exec /usr/bin/git "$@"; fi
        if test -f before; then exit 1; fi
        if test -f advance; then /usr/bin/git commit --allow-empty -qm advanced; fi
        if test -f compete; then
            branch=$(/usr/bin/sed -n 's/^branch=//p' .factory/factory.*/delivery.txt)
            /usr/bin/git branch "$branch"
        fi
        /usr/bin/git "$@"
        if test -f after; then exit 1; fi
        exit 0 ;;
    *) echo "$1" >> unexpected; exit 1 ;;
esac
exec /usr/bin/git "$@""#,
    );
    repo
}

impl Fixture {
    fn hash(&self) -> String {
        self.sha(&self.0.join(".factory").join(RUN).join("report.txt"))
    }

    fn branch(&self) -> String {
        format!("feat/local-{}", &self.hash()[..12])
    }

    fn local_command(&self, hash: &str, flags: &[&str]) -> Command {
        let mut cmd = self.command(env!("CARGO_BIN_EXE_factory"));
        cmd.args(["deliver", "--project", ".", "--run", RUN, "--approve", hash])
            .args(flags);
        cmd
    }

    fn deliver_local(&self, expected: i32) -> Output {
        let out = self.local_command(&self.hash(), FLAGS).output().unwrap();
        assert_eq!(out.status.code(), Some(expected), "{out:?}");
        assert!(!self.0.join("unexpected").exists());
        for text in [&out.stdout, &out.stderr] {
            assert!(!String::from_utf8_lossy(text).contains("PRIVATE_MARKER"));
        }
        out
    }

    fn verify_local_branch(&self, head: &str) -> String {
        let branch = self.branch();
        let sha = self.git(&["rev-parse", &format!("refs/heads/{branch}")]);
        assert_eq!(self.git(&["log", "-1", "--format=%P", &sha]), head);
        assert_eq!(self.git(&["diff", "--name-only", head, &sha]), "src/a.mjs");
        assert_eq!(
            self.git(&["rev-parse", &format!("{sha}:src/a.mjs")]),
            self.git(&[
                "hash-object",
                &format!(".factory/{RUN}/candidate/src/a.mjs")
            ])
        );
        assert_eq!(
            self.git(&["rev-list", "--count", &format!("{head}..{sha}")]),
            "1"
        );
        assert!(
            !self
                .git(&["log", "-1", "--format=%B", &sha])
                .contains("PRIVATE_MARKER")
        );
        assert_eq!(
            fs::read_to_string(self.0.join("written")).unwrap(),
            "commit\n"
        );
        sha
    }
}

#[test]
fn creates_only_the_reviewed_local_commit_with_or_without_origin() {
    for origin in [false, true] {
        let p = project(Some("approve"));
        if !origin {
            p.git(&["remote", "remove", "origin"]);
        }
        let base = p.git(&["rev-parse", "HEAD"]);
        let index = fs::read(p.0.join(".git/index")).unwrap();
        let files = ["src/a.mjs", "package.json", "tests/a.test.mjs", TASK]
            .map(|name| (name, fs::read(p.0.join(name)).unwrap()));
        fs::write(p.0.join("notes"), "PRIVATE_MARKER").unwrap();
        let hook = p.0.join(".git/hooks/reference-transaction");
        fs::write(&hook, "#!/bin/sh\necho hook >> unexpected\nexit 1\n").unwrap();
        fs::set_permissions(hook, fs::Permissions::from_mode(0o700)).unwrap();
        let out = p.deliver_local(0);
        let sha = p.verify_local_branch(&base);
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(text.contains(&p.branch()) && text.contains(&sha));
        let receipt = p.0.join(".factory").join(RUN).join("delivery.txt");
        assert_eq!(
            fs::metadata(&receipt).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(fs::read_to_string(receipt).unwrap().contains(&sha));
        p.deliver_local(1);
        assert_eq!(p.verify_local_branch(&base), sha);
        assert_eq!(p.git(&["branch", "--show-current"]), "main");
        assert_eq!(p.git(&["rev-parse", "HEAD"]), base);
        assert_eq!(fs::read(p.0.join(".git/index")).unwrap(), index);
        for (name, expected) in files {
            assert_eq!(fs::read(p.0.join(name)).unwrap(), expected);
        }
        assert_eq!(
            fs::read_to_string(p.0.join("notes")).unwrap(),
            "PRIVATE_MARKER"
        );
        assert_eq!(
            p.git(&["--git-dir=remote", "branch", "--format=%(refname)"]),
            "refs/heads/main"
        );
    }
}

#[test]
fn requires_distinct_local_permissions_and_approved_local_origin() {
    let p = project(Some("approve"));
    let hash = p.hash();
    for flags in [
        &[][..],
        &["--commit"],
        &["--local-branch"],
        &["--commit", "--local-branch"],
        &["--local-branch", "--commit", "--push"],
        &["--local-branch", "--commit", "--draft-pr"],
    ] {
        assert_eq!(
            p.local_command(&hash, flags).status().unwrap().code(),
            Some(2)
        );
    }
    assert_eq!(
        p.local_command(&"b".repeat(64), FLAGS)
            .status()
            .unwrap()
            .code(),
        Some(1)
    );
    assert!(!p.deliver("FAIL_PR", "no").status.success());
    assert!(!p.0.join("written").exists());
    for choice in [None, Some("decline"), Some("changes")] {
        let p = project(choice);
        let refs = p.git(&["show-ref"]);
        p.deliver_local(1);
        assert_eq!(p.git(&["show-ref"]), refs);
        assert!(!p.0.join("written").exists());
    }
    let issue = Fixture::new();
    issue.decide(&request(&issue.panel("pt"), "approve"), 0);
    issue.deliver_local(1);
    let help =
        super::super::super::checked(Command::new(env!("CARGO_BIN_EXE_factory")).arg("--help"));
    assert!(help.contains("factory deliver --project <dir> --run <id> --approve <report-sha256> --local-branch --commit"));
}

#[test]
fn rejects_stale_inputs_and_conflicting_refs_before_creating_a_commit() {
    let p = project(Some("approve"));
    let dir = p.0.join(".factory").join(RUN);
    for path in [
        p.0.join(TASK),
        p.0.join("src/a.mjs"),
        dir.join("change.patch"),
        dir.join("candidate/src/a.mjs"),
        dir.join("base/src/a.mjs"),
        dir.join("stages-v1.tsv"),
        dir.join("decision.txt"),
        dir.with_file_name(format!("selection-{}.tsv", "a".repeat(64))),
    ] {
        let before = fs::read(&path).unwrap();
        fs::write(&path, "edited").unwrap();
        p.deliver_local(1);
        fs::write(path, before).unwrap();
    }
    let report = dir.join("report.txt");
    let before = fs::read_to_string(&report).unwrap();
    fs::write(
        &report,
        before.replace("acceptance_sha256=", "acceptance_sha256=0"),
    )
    .unwrap();
    p.deliver_local(1);
    fs::write(&report, before).unwrap();
    p.git(&["commit", "--allow-empty", "-qm", "next"]);
    p.deliver_local(1);
    assert!(!p.0.join("written").exists());
    for symbolic in [false, true] {
        let p = project(Some("approve"));
        let target = format!("refs/heads/{}", p.branch());
        if symbolic {
            p.git(&["symbolic-ref", &target, "refs/heads/main"]);
        } else {
            p.git(&["branch", &p.branch()]);
        }
        let refs = p.git(&["show-ref"]);
        p.deliver_local(1);
        assert_eq!(p.git(&["show-ref"]), refs);
        assert!(!p.0.join("written").exists());
    }
}

#[test]
fn concurrent_delivery_creates_one_commit_and_cannot_replay_after_branch_removal() {
    let p = project(Some("approve"));
    let head = p.git(&["rev-parse", "HEAD"]);
    let mut cmd = p.local_command(&p.hash(), FLAGS);
    let a = cmd.spawn().unwrap();
    let b = cmd.spawn().unwrap();
    let mut codes = [a, b].map(|mut c| c.wait().unwrap().code().unwrap());
    codes.sort();
    assert_eq!(codes, [0, 1]);
    let sha = p.verify_local_branch(&head);
    p.git(&[
        "update-ref",
        "-d",
        &format!("refs/heads/{}", p.branch()),
        &sha,
    ]);
    p.deliver_local(1);
    assert_eq!(p.git(&["branch", "--format=%(refname)"]), "refs/heads/main");
    assert_eq!(fs::read_to_string(p.0.join("written")).unwrap(), "commit\n");
}

#[test]
fn interruption_and_head_drift_do_not_replay_a_commit_or_move_the_working_branch() {
    for stage in ["before", "after", "advance", "compete", "task-drift"] {
        let p = project(Some("approve"));
        let head = p.git(&["rev-parse", "HEAD"]);
        fs::write(p.0.join(stage), "").unwrap();
        p.deliver_local(1);
        p.deliver_local(1);
        assert_eq!(fs::read_to_string(p.0.join("written")).unwrap(), "commit\n");
        if stage == "after" {
            p.verify_local_branch(&head);
        } else if stage == "compete" {
            assert_eq!(p.git(&["rev-parse", &p.branch()]), head);
        } else {
            assert_eq!(p.git(&["branch", "--format=%(refname)"]), "refs/heads/main");
        }
        assert_eq!(p.git(&["branch", "--show-current"]), "main");
    }
    let p = project(Some("approve"));
    symlink(
        p.0.join(TASK),
        p.0.join(".factory").join(RUN).join("delivery.txt"),
    )
    .unwrap();
    p.deliver_local(1);
    assert_eq!(fs::read_to_string(p.0.join(TASK)).unwrap(), super::TEXT);
    assert!(!p.0.join("written").exists());
}

#[test]
fn no_identity_or_unrelated_staged_change_consumes_no_delivery() {
    let p = project(Some("approve"));
    p.git(&["config", "--unset", "user.email"]);
    p.deliver_local(1);
    p.git(&["config", "user.email", "factory@example.test"]);
    fs::write(p.0.join("notes"), "PRIVATE_MARKER").unwrap();
    p.git(&["add", "notes"]);
    let index = fs::read(p.0.join(".git/index")).unwrap();
    p.deliver_local(1);
    assert_eq!(fs::read(p.0.join(".git/index")).unwrap(), index);
    assert!(!p.0.join(".factory").join(RUN).join("delivery.txt").exists());
    assert!(!p.0.join("written").exists());
}
