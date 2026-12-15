#[path = "feedback/cases.rs"]
mod cases;
#[path = "feedback/history.rs"]
mod history;
#[path = "feedback/recurring.rs"]
mod recurring;

use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::Command,
};

const ID: &str = "factory.Example123";
const INPUT: &str = "category=missed_requirement\nexpected=Deadline of two seconds\nobserved=PRIVATE_NOTE\nrole=qa\ncriterion=CA-01\n";

struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn digest(file: &Path) -> String {
    let out = Command::new("/usr/bin/shasum")
        .args(["-a", "256"])
        .arg(file)
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout[..64].to_vec()).unwrap()
}

fn refused(cmd: &mut Command, code: i32) {
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(code));
    assert!(out.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&out.stderr).contains("PRIVATE"));
}

impl Project {
    fn new() -> Self {
        let out = Command::new("/usr/bin/mktemp")
            .arg("-d")
            .arg(std::env::temp_dir().join("feedback.XXXXXXXX"))
            .output()
            .unwrap();
        assert!(out.status.success());
        let p = Self(String::from_utf8(out.stdout).unwrap().trim().into());
        fs::create_dir_all(p.dir()).unwrap();
        fs::write(
            p.report(),
            format!(
                "profile=Rust\nbase_sha256={}\nstate=failed\n",
                "a".repeat(64)
            ),
        )
        .unwrap();
        fs::write(p.input(), INPUT).unwrap();
        p
    }

    fn dir(&self) -> PathBuf {
        self.0.join(".factory").join(ID)
    }

    fn report(&self) -> PathBuf {
        self.dir().join("report.txt")
    }

    fn input(&self) -> PathBuf {
        self.dir().join("note.txt")
    }

    fn log(&self) -> PathBuf {
        self.dir().join("feedback.tsv")
    }

    fn select(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_factory"));
        cmd.current_dir(&self.0).env("PATH", &self.0).args([
            "feedback",
            "--project",
            ".",
            "--run",
            ID,
            "--report",
            &digest(&self.report()),
        ]);
        cmd
    }

    fn command(&self) -> Command {
        let mut cmd = self.select();
        cmd.arg("--input").arg(self.input());
        cmd
    }

    fn submit(&self) -> String {
        let out = self.command().output().unwrap();
        assert!(out.status.success(), "exit {:?}", out.status.code());
        assert!(out.stderr.is_empty());
        let text = String::from_utf8(out.stdout).unwrap();
        let id = text.trim().strip_prefix("feedback_id=").unwrap();
        assert_eq!(id.len(), 64);
        assert!(id.bytes().all(|b| b.is_ascii_hexdigit()));
        id.into()
    }
}

#[test]
fn feedback_is_private_repeatable_and_correctable_without_changing_the_run() {
    let p = Project::new();
    let original = digest(&p.report());
    let first = p.submit();
    assert_eq!(first, p.submit());
    let log = fs::read_to_string(p.log()).unwrap();
    assert_eq!(log.lines().count(), 1);
    assert_eq!(
        p.log().metadata().unwrap().permissions().mode() & 0o777,
        0o600
    );
    for field in [
        format!("id={first}"),
        format!("run={ID}"),
        format!("report_sha256={original}"),
        "status=pending_review".into(),
    ] {
        assert!(log.split_whitespace().any(|key| key == field));
    }
    for field in INPUT.lines() {
        assert!(log.contains(field));
    }
    fs::write(
        p.input(),
        format!("category=useful_result\nexpected=A\nobserved=B\nsupersedes={first}\n"),
    )
    .unwrap();
    let next = p.submit();
    assert_ne!(first, next);
    assert_eq!(next, p.submit());
    let updated = fs::read_to_string(p.log()).unwrap();
    assert!(updated.starts_with(&log));
    assert_eq!(updated.lines().count(), 2);
    assert!(
        updated
            .lines()
            .last()
            .unwrap()
            .contains(&format!("supersedes={first}"))
    );
    assert_eq!(digest(&p.report()), original);
    fs::write(p.input(), format!("{INPUT}supersedes={first}\n")).unwrap();
    refused(&mut p.command(), 1);
    assert_eq!(fs::read_to_string(p.log()).unwrap(), updated);
}

#[test]
fn proposal_keeps_all_evidence_unchanged_and_notes_out_of_board() {
    let p = Project::new();
    for name in ["gh", "git", "codex", "claude"] {
        let path = p.0.join(name);
        fs::write(&path, "#!/bin/sh\n: > invoked\nexit 1\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let files = [
        "change.patch",
        "review.txt",
        "source.rs",
        "worker.log",
        "prompt.txt",
        "contact.txt",
    ];
    for file in files {
        fs::write(p.dir().join(file), format!("PRIVATE_{file}")).unwrap();
    }
    let patch = digest(&p.dir().join("change.patch"));
    let review = digest(&p.dir().join("review.txt"));
    let hash = "b".repeat(64);
    let report = format!(
        "profile=Rust\nengineer=dev codex OpenAI\nreviewer=judge claude Anthropic\nfile=PRIVATE_SOURCE\nbase_sha256={hash}\nreview_sha256={review}\nacceptance_sha256={hash}\nbase_passed=83\nbase_satisfied=false\ndispatch=engineer\ncandidate_passed=83\ncandidate_satisfied=true\ndispatch=reviewer\nreview=approved\ncandidate_sha256={hash}\npatch_sha256={patch}\nelapsed_ms=10\nstate=review_required\n"
    );
    fs::write(p.report(), &report).unwrap();
    let original = digest(&p.report());
    p.submit();
    assert!(!p.0.join("invoked").exists());
    assert_eq!(fs::read_to_string(p.report()).unwrap(), report);
    assert_eq!(digest(&p.report()), original);
    let log = fs::read_to_string(p.log()).unwrap();
    assert_eq!(log.matches("PRIVATE").count(), 1);
    assert!(log.contains("PRIVATE_NOTE"));
    for file in files {
        assert_eq!(
            fs::read_to_string(p.dir().join(file)).unwrap(),
            format!("PRIVATE_{file}")
        );
    }
    let out = Command::new(env!("CARGO_BIN_EXE_factory"))
        .current_dir(&p.0)
        .env("PATH", "/nonexistent")
        .args(["board", "--project", ".", "--run", ID])
        .output()
        .unwrap();
    assert!(out.status.success());
    let html = String::from_utf8(out.stdout).unwrap();
    assert!(html.contains("data-state=\"review\""));
    assert!(!html.contains("PRIVATE"));
}

#[test]
fn rejects_stale_incomplete_or_unfinished_reports() {
    let p = Project::new();
    let mut stale = p.command();
    let hash = "a".repeat(64);
    // A valid 64 KiB prefix must not hide an extra byte after approval.
    let tail = format!("\nbase_sha256={hash}\nstate=failed\n");
    let limit = format!("file={}{}", "x".repeat(65536 - 5 - tail.len()), tail);
    fs::write(p.report(), &limit).unwrap();
    let mut at_limit = p.command();
    fs::write(p.report(), format!("{limit}x")).unwrap();
    refused(&mut at_limit, 1);
    for invalid in [
        "state=failed\n".to_string(),
        format!("base_sha256={}\nstate=failed\n", "x".repeat(64)),
        format!("base_sha256={hash}\nstate=review_pending\n"),
        format!("base_sha256={hash}\nstate=failed"),
        format!("base_sha256={hash}\nstate=failed\nstate=failed\n"),
    ] {
        fs::write(p.report(), invalid).unwrap();
        refused(&mut p.command(), 1);
    }
    fs::write(
        p.report(),
        format!("base_sha256={hash}\nstate=already_satisfied\n"),
    )
    .unwrap();
    refused(&mut stale, 1);
    assert!(!p.log().exists());
    p.submit();
    let before = fs::read(p.log()).unwrap();
    fs::write(p.report(), format!("base_sha256={hash}\nstate=failed\n")).unwrap();
    refused(&mut p.command(), 1);
    assert_eq!(fs::read(p.log()).unwrap(), before);
}

#[test]
fn concurrent_retries_create_one_entry() {
    let p = Project::new();
    let (a, b) = std::thread::scope(|s| {
        let first = s.spawn(|| p.submit());
        let second = p.submit();
        (first.join().unwrap(), second)
    });
    assert_eq!(a, b);
    assert_eq!(fs::read_to_string(p.log()).unwrap().lines().count(), 1);
}

#[test]
fn requires_an_explicit_local_run_and_rejects_references_across_projects() {
    let p = Project::new();
    let q = Project::new();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_factory"));
    refused(cmd.arg("feedback"), 2);
    refused(
        cmd.args([
            "--project",
            ".",
            "--run",
            ID,
            "--report",
            "PRIVATE",
            "--wrong",
            "PRIVATE",
        ]),
        2,
    );
    refused(p.command().current_dir(&q.0), 1);
    let first = p.submit();
    fs::write(q.input(), format!("{INPUT}supersedes={first}\n")).unwrap();
    refused(&mut q.command(), 1);
    assert!(!q.log().exists());
    fs::write(q.input(), INPUT).unwrap();
    assert_ne!(first, q.submit());
    fs::copy(p.log(), q.log()).unwrap();
    refused(&mut q.command(), 1);
}

#[test]
fn rejects_links_public_journals_and_partial_records() {
    let p = Project::new();
    let q = Project::new();
    let before = fs::read(q.input()).unwrap();
    fs::remove_file(p.input()).unwrap();
    symlink(q.input(), p.input()).unwrap();
    refused(&mut p.command(), 1);
    fs::remove_file(p.input()).unwrap();
    fs::hard_link(q.input(), p.input()).unwrap();
    refused(&mut p.command(), 1);
    fs::remove_file(p.input()).unwrap();
    fs::write(p.input(), INPUT).unwrap();
    symlink(q.input(), p.log()).unwrap();
    refused(&mut p.command(), 1);
    assert_eq!(fs::read(q.input()).unwrap(), before);
    fs::remove_file(p.log()).unwrap();
    let id = p.submit();
    fs::set_permissions(p.log(), fs::Permissions::from_mode(0o644)).unwrap();
    refused(&mut p.command(), 1);
    fs::set_permissions(p.log(), fs::Permissions::from_mode(0o600)).unwrap();
    let log = fs::read_to_string(p.log()).unwrap();
    fs::write(p.log(), log.trim_end()).unwrap();
    refused(&mut p.command(), 1);
    fs::write(p.log(), log.replace("PRIVATE_NOTE", "changed")).unwrap();
    fs::write(p.input(), format!("{INPUT}supersedes={id}\n")).unwrap();
    refused(&mut p.command(), 1);
}

#[test]
fn journal_accepts_the_last_fitting_entry_and_rejects_overflow_without_writing() {
    let p = Project::new();
    p.submit();
    let first = fs::read_to_string(p.log()).unwrap();
    // Pad the fixture with full records, leaving room for exactly one more.
    let remaining = 1_048_576 % first.len();
    fs::write(
        p.input(),
        INPUT.replace(
            "PRIVATE_NOTE",
            &"x".repeat("PRIVATE_NOTE".len() + remaining),
        ),
    )
    .unwrap();
    p.submit();
    let mut prefix = fs::read_to_string(p.log()).unwrap();
    prefix.push_str(&first.repeat(1_048_576 / first.len() - 3));
    fs::write(p.log(), &prefix).unwrap();
    fs::write(p.input(), INPUT.replace("PRIVATE_NOTE", "private_note")).unwrap();
    p.submit();
    let full = fs::read_to_string(p.log()).unwrap();
    assert_eq!(full.len(), 1_048_576);
    assert!(full.starts_with(&prefix));
    p.submit();
    fs::write(p.input(), INPUT.replace("PRIVATE_NOTE", "different")).unwrap();
    refused(&mut p.command(), 1);
    assert_eq!(fs::read_to_string(p.log()).unwrap(), full);
}

#[test]
fn accepts_only_bounded_structured_observations() {
    let p = Project::new();
    for note in [
        INPUT.replace("category=missed_requirement\n", ""),
        INPUT.replace("missed_requirement", "other"),
        INPUT.replace("qa", "qa2"),
        INPUT.replace("CA-01", "CA-0"),
        INPUT.replace("CA-01", "CA-0X"),
        INPUT.replace("PRIVATE_NOTE", "   "),
        INPUT.replace("PRIVATE_NOTE", "x\ty"),
        INPUT.replace("PRIVATE_NOTE", &"x".repeat(1001)),
        format!("{INPUT}supersedes=ff\n"),
        format!("{INPUT}role=qa\n"),
        format!("{INPUT}raw_prompt=PRIVATE\n"),
        format!("{INPUT}PRIVATE\n"),
        "x".repeat(4097),
    ] {
        fs::write(p.input(), note).unwrap();
        refused(&mut p.command(), 1);
    }
    assert!(!p.log().exists());
    let note = format!(
        "category=unnecessary_step\nexpected=skip\nobserved={}\n",
        "x".repeat(1000)
    );
    fs::write(p.input(), &note).unwrap();
    let first = p.submit();
    fs::write(p.input(), note.lines().rev().collect::<Vec<_>>().join("\n")).unwrap();
    assert_eq!(first, p.submit());
}
