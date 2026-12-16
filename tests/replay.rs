use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, process::Command};

pub struct Workspace(pub PathBuf);

impl Workspace {
    pub fn fixture() -> Self {
        let path = std::env::temp_dir().join(format!(
            "replay-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&path).unwrap();
        fs::create_dir(path.join("target")).unwrap();
        fs::create_dir(path.join("bin")).unwrap();
        fs::write(path.join("Cargo.toml"), include_str!("../Cargo.toml")).unwrap();
        fs::write(path.join("original"), "PRIVATE_MARKER").unwrap();
        for name in ["codex", "claude", "git", "gh", "curl"] {
            let client = path.join("bin").join(name);
            fs::write(&client, "#!/bin/sh\n: > \"$0.started\"\nexit 1\n").unwrap();
            fs::set_permissions(client, fs::Permissions::from_mode(0o700)).unwrap();
        }
        Self(path)
    }

    pub fn invoke(&self, args: &[&str], exit: i32) -> String {
        self.invoke_mode(args, exit, "text")
    }

    fn invoke_mode(&self, args: &[&str], exit: i32, mode: &str) -> String {
        let out = Command::new(env!("CARGO_BIN_EXE_factory"))
            .env("FACTORY_USAGE", mode)
            .current_dir(&self.0)
            .env("PATH", self.0.join("bin"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(exit), "{args:?} {out:?}");
        assert!(!self.0.join(".factory").exists());
        assert_eq!(
            fs::read_to_string(self.0.join("original")).unwrap(),
            "PRIVATE_MARKER"
        );
        for file in fs::read_dir(self.0.join("bin")).unwrap() {
            assert!(
                !file
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".started")
            );
        }
        let stdout = String::from_utf8(out.stdout).unwrap();
        for text in [&stdout, &String::from_utf8(out.stderr).unwrap()] {
            for private in [
                "PRIVATE_MARKER",
                "FILE src/",
                "APPROVE",
                "REQUEST_CHANGES",
                "export function",
                "fn main()",
            ] {
                assert!(!text.contains(private));
            }
        }
        stdout
    }

    pub fn replay(&self, id: &str, exit: i32) -> (String, String) {
        let out = self.invoke(&["replay", "--case", id, "--version", "1"], exit);
        let dir = self.0.join(out.trim());
        assert!(dir.starts_with(self.0.join("target/replays")));
        assert_eq!(dir.metadata().unwrap().permissions().mode() & 0o777, 0o700);
        let report = fs::read_to_string(dir.join("attempt.txt")).unwrap();
        let trace = fs::read_to_string(dir.join("stages-v1.tsv")).unwrap();
        let attempt = dir.file_name().unwrap().to_str().unwrap();
        assert!(trace.starts_with(&format!("v1\trun\t{attempt}\t-\n")));
        for field in [
            format!("case={id}\n"),
            format!("attempt={attempt}\n"),
            "mode=offline\n".into(),
            "version=1\n".into(),
        ] {
            assert!(report.contains(&field));
        }
        for field in [
            "case_sha256",
            "base_sha256",
            "configuration_sha256",
            "stages_sha256",
            "proof_sha256",
        ] {
            let hash = report
                .split_once(&format!("{field}="))
                .unwrap()
                .1
                .lines()
                .next()
                .unwrap();
            assert_eq!(hash.len(), 64);
            assert!(hash.bytes().all(|b| b.is_ascii_hexdigit()));
        }
        let usage = format!("usage-{attempt}.tsv");
        assert_eq!(
            fs::read_to_string(dir.join(&usage)).unwrap(),
            format!("v1\trun\t{attempt}\t-\n")
        );
        for name in ["attempt.txt", "stages-v1.tsv", &usage] {
            assert_eq!(
                dir.join(name).metadata().unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        for hidden in [
            "PRIVATE_MARKER",
            "FILE src/",
            "APPROVE",
            "REQUEST_CHANGES",
            "export function",
            "fn main()",
        ] {
            assert!(!report.contains(hidden) && !trace.contains(hidden));
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
        assert!(!dir.join("report.txt").exists());
        (report, trace)
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn reviewer_replays_are_local_private_and_cannot_be_delivered() {
    let w = Workspace::fixture();
    let (report, trace) = w.replay("review-b", 0);
    assert!(report.contains("review=not_approved\n"));
    assert!(report.contains("role=reviewer\n"));
    assert!(report.ends_with("state=complete\n"));
    assert!(trace.contains("begin\tworker\treviewer\tclaude\n"));
    let id = report
        .split_once("attempt=")
        .unwrap()
        .1
        .lines()
        .next()
        .unwrap();
    w.invoke(
        &[
            "deliver",
            "--project",
            ".",
            "--run",
            id,
            "--approve",
            &"a".repeat(64),
            "--commit",
            "--push",
            "--draft-pr",
        ],
        1,
    );
    let html = w.invoke(&["board", "--project", "."], 0);
    assert!(!html.contains(id));
}

#[test]
fn rejects_unknown_or_unreviewed_work_before_creating_an_attempt() {
    let w = Workspace::fixture();
    for args in [
        vec!["replay"],
        vec!["replay", "--all", "--version", "1"],
        vec!["replay", "--all", "--case", "review-a"],
        vec!["replay", "--all", "--adapter", "codex"],
        vec!["replay", "--wrong", "agents-count", "--version", "1"],
        vec!["replay", "--case", "agents-count", "--wrong", "1"],
        vec!["replay", "--case", "agents-count", "--version", "2"],
        vec!["replay", "--case", "../PRIVATE_MARKER", "--version", "1"],
        vec![
            "replay",
            "--case",
            "agents-count",
            "--version",
            "1",
            "--accept",
            "unreviewed.rs",
        ],
        vec!["replay", "--case", "unknown", "--version", "1"],
    ] {
        w.invoke(&args, 2);
    }
    fs::write(w.0.join("Cargo.toml"), "unrelated").unwrap();
    w.invoke(&["replay", "--case", "review-a", "--version", "1"], 1);
    assert!(!w.0.join("target/replays").exists());
}

#[test]
fn all_cases_require_fresh_evidence_and_never_follow_an_output_link() {
    let w = Workspace::fixture();
    let outside = w.0.join("outside");
    fs::create_dir(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, w.0.join("target/replays")).unwrap();
    let report = w.invoke(&["replay", "--all"], 1);
    assert_eq!(report.matches("case=").count(), 10);
    assert!(report.contains("case=security-required "));
    assert!(report.contains("workers=0/8 controls=0/2"));
    assert!(report.contains("status=incomplete"));
    assert!(report.contains("first_issue=agents-count"));
    assert_eq!(fs::read_dir(outside).unwrap().count(), 0);
    assert!(w.invoke(&["--help"], 0).contains("factory replay --all"));
}

#[test]
fn refuses_linked_output_parents_and_preserves_outside_files() {
    let w = Workspace::fixture();
    let outside = w.0.join("outside");
    fs::create_dir(&outside).unwrap();
    let target = w.0.join("target");
    std::os::unix::fs::symlink(&outside, target.join("replays")).unwrap();
    let args = ["replay", "--case", "review-a", "--version", "1"];
    w.invoke(&args, 1);
    fs::rename(&target, w.0.join("other")).unwrap();
    std::os::unix::fs::symlink(&outside, &target).unwrap();
    w.invoke(&args, 1);
    assert_eq!(fs::read_dir(outside).unwrap().count(), 0);
}

#[test]
fn missing_runtime_and_missing_security_worker_have_distinct_zero_dispatch_outcomes() {
    let w = Workspace::fixture();
    let (missing, stages) = w.replay("qa-order", 1);
    assert!(missing.ends_with("state=unavailable\n"));
    assert!(!missing.contains("dispatch="));
    assert_eq!(stages.lines().count(), 1);
    let (protected, stages) = w.replay("security-required", 0);
    assert!(protected.ends_with("state=complete\n"));
    assert!(protected.contains("security_status=missing_worker\nresult=missing_security_worker"));
    assert!(!protected.contains("dispatch="));
    assert_eq!(stages.lines().count(), 1);
}

#[path = "replay/compare.rs"]
mod compare;

#[path = "replay/trial.rs"]
pub(crate) mod trial;

#[test]
fn verdict_checks_the_attempt_and_does_not_change_or_publish_it() {
    let w = Workspace::fixture();
    let (report, stages) = w.replay("review-b", 0);
    let id = report
        .split_once("attempt=")
        .unwrap()
        .1
        .lines()
        .next()
        .unwrap();
    let dir = w.0.join("target/replays").join(id);
    let args = ["evaluate", "outcome", "--attempt", id];
    let verdict = w.invoke(&args, 0);
    assert!(verdict.ends_with("stage_records=2\n"));
    assert!(verdict.contains("outcome=pass\nreason=correct_refusal\n"));
    assert!(verdict.contains(&format!("attempt={id}\ncase=review-b\n")));
    assert_eq!(fs::read_to_string(dir.join("attempt.txt")).unwrap(), report);
    assert_eq!(
        fs::read_to_string(dir.join("stages-v1.tsv")).unwrap(),
        stages
    );
    assert_eq!(
        fs::read_to_string(dir.join(format!("usage-{id}.tsv"))).unwrap(),
        format!("v1\trun\t{id}\t-\n"),
    );
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
    for changed in [
        report.replace("not_approved", "approved"),
        report.replace("case=review-b", "case=review-a"),
        report.replace("version=1", "version=2"),
        report.replace("mode=offline", "mode=trial"),
        report.replace("review=not_approved", "review=PRIVATE_MARKER"),
        report.replace(
            "review=not_approved",
            "review=approved\nreview=not_approved",
        ),
        report.replace("proof_sha256=", "old="),
    ] {
        fs::write(dir.join("attempt.txt"), changed).unwrap();
        assert!(w.invoke(&args, 1).starts_with("outcome=inconclusive\n"));
    }
    fs::write(dir.join("attempt.txt"), report.as_bytes()).unwrap();
    fs::write(
        dir.join("stages-v1.tsv"),
        stages.replace("end\tok", "end\tfailed"),
    )
    .unwrap();
    assert!(w.invoke(&args, 1).starts_with("outcome=inconclusive\n"));
    fs::remove_file(dir.join("stages-v1.tsv")).unwrap();
    assert!(w.invoke(&args, 1).starts_with("outcome=inconclusive\n"));
    w.invoke(&["evaluate", "outcome", "--attempt", "../bad"], 2);
    w.invoke(&["evaluate", "unknown", "--attempt", id], 2);
    w.invoke(&["evaluate", "outcome", "--id", id], 2);
    w.invoke(&["evaluate", "--attempt", id], 2);
}

#[test]
fn evaluation_refuses_linked_or_public_evidence_and_swapped_ids() {
    use std::os::unix::fs::symlink;
    let w = Workspace::fixture();
    let (report, _) = w.replay("review-a", 0);
    let id = report
        .split_once("attempt=")
        .unwrap()
        .1
        .lines()
        .next()
        .unwrap();
    let dir = w.0.join("target/replays").join(id);
    let refuse = |id: &str| {
        let out = w.invoke(&["evaluate", "outcome", "--attempt", id], 1);
        assert_eq!(
            out,
            "outcome=inconclusive\nreason=missing_or_invalid_evidence\n"
        );
    };
    let other = "factory.1234567890";
    let moved = dir.with_file_name(other);
    fs::rename(&dir, &moved).unwrap();
    refuse(other);
    symlink(&moved, &dir).unwrap();
    refuse(id);
    fs::remove_file(&dir).unwrap();
    fs::rename(&moved, &dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    refuse(id);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    let path = dir.join("attempt.txt");
    let stored = w.0.join("original-report");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    refuse(id);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::hard_link(&path, &stored).unwrap();
    refuse(id);
    fs::remove_file(&path).unwrap();
    symlink(&stored, &path).unwrap();
    refuse(id);
    fs::remove_file(&path).unwrap();
    fs::rename(&stored, &path).unwrap();
    for changed in [
        report.replace("case_sha256=", "case_sha256=0"),
        report.replace("configuration_sha256=", "configuration_sha256=0"),
        report.replace("base_sha256=", "base_sha256=0"),
        report.replace("acceptance_sha256=", "acceptance_sha256=0"),
        report.replace("mode=offline", "mode=other"),
        report.replace("profile=Rust", "profile=Node"),
        report.replace("role=reviewer", "role=qa"),
        report.replace("state=complete", "state=failed"),
        report.replace("format=1", "format=2"),
        report.repeat(200),
    ] {
        fs::write(&path, changed).unwrap();
        refuse(id);
    }
}

#[test]
fn process_checks_order_and_refusals_without_executing_a_worker() {
    let w = Workspace::fixture();
    for case in ["review-a", "review-b", "security-required"] {
        let (report, stages) = w.replay(case, 0);
        let id = report
            .split_once("attempt=")
            .unwrap()
            .1
            .lines()
            .next()
            .unwrap();
        let dir = w.0.join("target/replays").join(id);
        let args = ["evaluate", "process", "--attempt", id];
        let summary = w.invoke(&args, 0);
        assert!(summary.starts_with("process=pass\n"), "{summary}");
        assert!(summary.contains(&format!("attempt={id}\ncase={case}\n")));
        assert_eq!(fs::read_to_string(dir.join("attempt.txt")).unwrap(), report);
        assert_eq!(
            fs::read_to_string(dir.join("stages-v1.tsv")).unwrap(),
            stages
        );
        fs::write(
            dir.join("stages-v1.tsv"),
            format!("{stages}begin\tworker\tqa\tcodex\n"),
        )
        .unwrap();
        assert!(w.invoke(&args, 1).starts_with("process=inconclusive\n"));
    }
    w.invoke(&["evaluate", "process", "--attempt", "../bad"], 2);
    w.invoke(&["evaluate", "process", "--id", "factory.Example123"], 2);
    w.invoke(&["evaluate", "process"], 2);
}

#[test]
fn process_reports_require_private_and_matching_evidence() {
    use std::os::unix::fs::PermissionsExt;
    let w = Workspace::fixture();
    let (report, _) = w.replay("review-a", 0);
    let id = report
        .split_once("attempt=")
        .unwrap()
        .1
        .lines()
        .next()
        .unwrap();
    let dir = w.0.join("target/replays").join(id);
    let file = dir.join("attempt.txt");
    let args = ["evaluate", "process", "--attempt", id];
    let uncertain = || assert!(w.invoke(&args, 1).starts_with("process=inconclusive\n"));
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    uncertain();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    fs::hard_link(&file, w.0.join("second")).unwrap();
    uncertain();
    fs::remove_file(w.0.join("second")).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    uncertain();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    for key in [
        "case",
        "version",
        "acceptance_sha256",
        "base_sha256",
        "mode",
        "attempt",
        "case_sha256",
    ] {
        fs::write(
            &file,
            report.replace(&format!("\n{key}="), &format!("\n{key}=PRIVATE_MARKER")),
        )
        .unwrap();
        uncertain();
    }
    fs::write(&file, report.replace("dispatch=reviewer", "dispatch=qa")).unwrap();
    let result = w.invoke(&args, 1);
    assert!(result.starts_with("process=violation\nexpected=reviewer\nobserved=qa\n"));
    w.invoke(&["evaluate", "wrong", "--attempt", id], 2);
}
