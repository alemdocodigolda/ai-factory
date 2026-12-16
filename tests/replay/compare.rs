use super::{
    Workspace,
    trial::{REVIEW, approve, client, field},
};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

const ARGS: [&str; 7] = [
    "compare", "--role", "reviewer", "--left", "a.tsv", "--right", "b.tsv",
];

#[test]
fn tracking_only_accepts_a_guidance_comparison_and_never_creates_a_missing_project() {
    let w = fixture();
    let mut args = ARGS.to_vec();
    args.push("--track");
    w.invoke(&args, 2);
    args[1] = "--guidance";
    args[2] = ".factory/missing.tsv";
    let out = w.invoke(&args, 1);
    assert_eq!(
        out,
        "guidance=inconclusive\nreason=invalid_revision\ntracking=inconclusive\nactivated=false\n"
    );
    args.push("--track");
    w.invoke(&args, 2);
    args.pop();
    args[7] = "--activate";
    w.invoke(&args, 2);
}

#[test]
fn guidance_requires_a_private_plan_and_two_explicit_sides() {
    let w = fixture();
    let mut args = ARGS;
    args[1] = "--guidance";
    args[2] = ".factory/missing.tsv";
    assert_eq!(
        w.invoke(&args, 1),
        "guidance=inconclusive\nreason=invalid_revision\nactivated=false\n"
    );
    for index in [1, 3, 5] {
        let mut invalid = args;
        invalid[index] = "--other";
        assert!(w.invoke(&invalid, 2).is_empty());
    }
}

fn digest(path: &Path) -> String {
    let output = Command::new("/usr/bin/shasum")
        .args(["-a", "256"])
        .arg(path)
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()[..64].to_owned()
}

fn entry(w: &Workspace, id: &str) -> String {
    let dir = w.0.join("target/replays").join(id);
    let report = digest(&dir.join("attempt.txt"));
    let usage = digest(&dir.join(format!("usage-{id}.tsv")));
    let env = "a".repeat(64);
    format!("{id}\t{report}\t{usage}\t{env}\t1\tsimulated\n")
}

fn observe(w: &Workspace, case: &str, name: &str, answer: &str, price: &str) -> String {
    let mut args = REVIEW;
    args[2] = case;
    args[8] = name;
    fs::write(w.0.join(format!("bin/{name}.answer")), answer).unwrap();
    let preview = w.invoke(&args, 0);
    let id = field(&preview, "attempt");
    w.invoke(
        &approve(&args, &id, &field(&preview, "approval_sha256")),
        i32::from(answer.is_empty()),
    );
    // Only the synthetic fixture has cost data. Neither client reports a verified charge.
    let path =
        w.0.join("target/replays")
            .join(&id)
            .join(format!("usage-{id}.tsv"));
    let raw = fs::read_to_string(&path).unwrap();
    let prefix = raw.strip_suffix("-\t-\t-\t-\t-\t-\n").unwrap();
    fs::write(path, format!("{prefix}3\t0\t1\t-\t{price}\n")).unwrap();
    entry(w, &id)
}

fn manifest(w: &Workspace, path: &str, text: &str) {
    let path = w.0.join(path);
    fs::write(&path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
}

fn fixture() -> Workspace {
    let w = Workspace::fixture();
    for name in ["codex", "claude"] {
        client(&w, name, "/bin/cat \"$0.answer\"");
    }
    w
}

#[path = "compare/board.rs"]
mod board;

fn matched_reviews() -> Workspace {
    let w = fixture();
    let mut left = String::new();
    let mut right = String::new();
    let yes = "APPROVE";
    let no = "REQUEST_CHANGES";
    for (case, a, b, price) in [
        ("review-a", yes, yes, "0.03"),
        ("review-b", no, yes, "0"),
        ("review-c", yes, no, "0.07"),
        ("review-d", no, no, "0.10"),
    ] {
        left.push_str(&observe(&w, case, "codex", a, &format!("{price}\tUSD")));
        right.insert_str(0, &observe(&w, case, "claude", b, "-\t-"));
    }
    let (control, _) = w.replay("security-required", 0);
    left.push_str(&entry(&w, &field(&control, "attempt")));
    manifest(&w, "a.tsv", &left);
    manifest(&w, "b.tsv", &right);
    w
}

#[test]
fn compare_reports_the_gain_and_regression_even_when_four_reviews_tie() {
    let w = matched_reviews();
    let summary = w.invoke(&ARGS, 0);
    assert!(!summary.contains("unmatched="));
    assert_eq!(summary.matches("model=unverified").count(), 2);
    assert_eq!(summary.matches("failed=0/4 timeouts=0/4").count(), 2);
    for marker in [
        "origin=simulated_declared",
        "pairs=4",
        "excluded_control=",
        "case=review-b version=1 repetition=1 change=regression",
        "case=review-c version=1 repetition=1 change=gain",
        "gains=1 regressions=1 unchanged=2",
        "input_tokens=12(4/4)",
        "output_tokens=0(4/4)",
        "cost=0.20 USD(4/4)",
        "cost_per_verified_success=0.10 USD",
        "cost_per_verified_success=unavailable",
        "sample=small",
        "human_acceptance=not_assessed",
    ] {
        assert!(summary.contains(marker), "{marker} in {summary}");
    }
    assert_eq!(summary.matches("verified=2/4").count(), 2);
    assert_eq!(summary.matches("median_ms=").count(), 2);
    for name in ["codex", "claude"] {
        assert_eq!(
            fs::read_to_string(w.0.join(format!("bin/{name}.calls"))).unwrap(),
            "called\n".repeat(4)
        );
    }
    assert_eq!(w.invoke(&ARGS, 0), summary);
}

#[test]
fn compare_keeps_failures_visible_and_rejects_mixed_stale_or_duplicate_evidence() {
    let w = fixture();
    let a = observe(&w, "review-a", "codex", "", "0.05\tUSD");
    let b = observe(&w, "review-a", "claude", "APPROVE", "0.00\tUSD");
    manifest(&w, "a.tsv", &a);
    manifest(&w, "b.tsv", &b);
    let text = w.invoke(&ARGS, 0);
    assert!(
        text.contains("failed=1/1") && text.contains("inconclusive=1/1"),
        "{text}"
    );
    assert!(
        text.contains("cost=0.05 USD(1/1)")
            && text.contains("cost_per_verified_success=unavailable")
    );
    assert!(text.contains("cost_per_verified_success=0.00 USD"));
    for (bad, reason) in [
        (b.repeat(2), "duplicate"),
        (a.clone(), "duplicate"),
        (b.replace("simulated", "live"), "origin"),
        (b.replace(&"a".repeat(64), &"b".repeat(64)), "unmatched"),
        (b.replace("\t1\t", "\t2\t"), "unmatched"),
        (
            b.replace(b.split('\t').nth(1).unwrap(), &"0".repeat(64)),
            "stale",
        ),
        (
            b.replace(b.split('\t').nth(2).unwrap(), &"0".repeat(64)),
            "stale",
        ),
        (b.replace(b.split('\t').nth(2).unwrap(), "-"), "stale_usage"),
        (b.replace("simulated", "PRIVATE_MARKER"), "manifest"),
    ] {
        manifest(&w, "b.tsv", &bad);
        let text = w.invoke(&ARGS, 1);
        assert!(
            text.contains(reason) && !text.contains("verified="),
            "{text}"
        );
    }
    w.invoke(
        &[
            "compare", "--role", "control", "--left", "a.tsv", "--right", "b.tsv",
        ],
        2,
    );
    w.invoke(&["compare"], 2);
    let id = b.split('\t').next().unwrap();
    let path =
        w.0.join("target/replays")
            .join(id)
            .join(format!("usage-{id}.tsv"));
    fs::rename(&path, path.with_extension("withheld")).unwrap();
    manifest(&w, "b.tsv", &b.replace(b.split('\t').nth(2).unwrap(), "-"));
    assert!(w.invoke(&ARGS, 0).contains("cost=unavailable(0/1)"));
}

// Re-seal the local synthetic fixture after introducing a known process deviation.
fn seal(w: &Workspace, id: &str, mut text: String) -> String {
    let path = w.0.join("target/replays").join(id).join("attempt.txt");
    let state = field(&text, "state");
    let body = text.split_once("proof_sha256=").unwrap().0.to_owned();
    fs::write(&path, format!("{body}state={state}\n")).unwrap();
    text = format!("{body}proof_sha256={}\nstate={state}\n", digest(&path));
    fs::write(path, text).unwrap();
    entry(w, id)
}

#[test]
fn qa_verification_refuses_a_mismatched_process_even_with_a_sealed_report() {
    let w = Workspace::fixture();
    let mut args = REVIEW.to_vec();
    args[2] = "qa-order";
    args[6] = "qa";
    args.push("--keep-test");
    client(&w, "codex", "printf 'ACCEPTANCE\\nassert.equal(1,1);'");
    let (report, stages) = super::trial::run(&w, &args, 0);
    let id = field(&report, "attempt");
    let verify = ["trial", "verify", "--attempt", &id, "--assertion", "1"];
    w.invoke(&verify, 0);
    let path = w.0.join("target/replays").join(&id).join("stages-v1.tsv");
    fs::write(&path, stages.replace("worker\tqa", "worker\treviewer")).unwrap();
    let changed = report.replace(&field(&report, "stages_sha256"), &digest(&path));
    seal(&w, &id, changed);
    w.invoke(&verify, 1);
}

#[test]
fn historical_reviews_remain_readable_but_cannot_be_paired_with_new_prompts() {
    let w = fixture();
    let old = observe(&w, "review-a", "codex", "APPROVE", "-\t-");
    let new = observe(&w, "review-a", "claude", "APPROVE", "-\t-");
    let id = old.split('\t').next().unwrap();
    let path = w.0.join("target/replays").join(id).join("attempt.txt");
    let report = fs::read_to_string(&path).unwrap();
    let (legacy, _) = w.replay("review-a", 0);
    let previous = field(&legacy, "input_sha256");
    let current = field(&report, "input_sha256");
    assert_ne!(previous, current);
    let historical = report.replace(&current, &previous);
    fs::write(&path, historical.split_once("approval_sha256=").unwrap().0).unwrap();
    let historical = historical.replace(&field(&report, "approval_sha256"), &digest(&path));
    manifest(&w, "a.tsv", &seal(&w, id, historical));
    manifest(&w, "b.tsv", &new);
    assert!(
        w.invoke(&["evaluate", "outcome", "--attempt", id], 0)
            .starts_with("outcome=pass\n")
    );
    let comparison = w.invoke(&ARGS, 1);
    assert!(comparison.contains("unmatched=left") && comparison.contains("unmatched=right"));
    let another = observe(&w, "review-a", "codex", "APPROVE", "-\t-");
    let historical = entry(&w, id);
    manifest(&w, "a.tsv", &format!("{historical}{another}"));
    assert!(w.invoke(&ARGS, 1).contains("duplicate_case"));
}

#[test]
fn compare_counts_a_timeout_and_a_process_deviation_without_retrying() {
    let w = fixture();
    let a = observe(&w, "review-a", "codex", "", "0.01\tUSD");
    let b = observe(&w, "review-a", "claude", "APPROVE", "0.02\tUSD");
    let id = a.split('\t').next().unwrap();
    let dir = w.0.join("target/replays").join(id);
    let stages = dir.join("stages-v1.tsv");
    let trace = fs::read_to_string(&stages).unwrap();
    let start = trace.split_once("end\tfailed\t").unwrap().0;
    fs::write(&stages, format!("{start}end\tfailed\t41\nstop\ttimeout\n")).unwrap();
    let report = fs::read_to_string(dir.join("attempt.txt")).unwrap();
    let changed = report
        .replace("client_status=returned", "client_status=timeout")
        .replace(&field(&report, "stages_sha256"), &digest(&stages));
    manifest(&w, "a.tsv", &seal(&w, id, changed.clone()));
    let right = b.split('\t').next().unwrap();
    let path = w.0.join("target/replays").join(right).join("attempt.txt");
    let report = fs::read_to_string(path)
        .unwrap()
        .replace("dispatch=reviewer", "dispatch=qa");
    manifest(&w, "b.tsv", &seal(&w, right, report));
    let out = w.invoke(&ARGS, 0);
    for marker in [
        "timeouts=1/1",
        "median_ms=41(1/1)",
        "violations=1/1",
        "change=regression",
        "outcome_pass=1/1",
    ] {
        assert!(out.contains(marker), "{marker} in {out}");
    }
    assert_eq!(out.matches("verified=0/1").count(), 2);
    let stopped = changed.replace("client_status=timeout", "client_status=failed");
    manifest(&w, "a.tsv", &seal(&w, id, stopped));
    assert!(w.invoke(&ARGS, 0).contains("timeouts=1/1"));
    let bad = changed.replace("approval_sha256=", "missing=");
    manifest(&w, "a.tsv", &seal(&w, id, bad));
    assert!(w.invoke(&ARGS, 1).contains("stale_evidence"));
    assert_eq!(
        out.matches("cost_per_verified_success=unavailable").count(),
        2
    );
    assert_eq!(
        fs::read_to_string(w.0.join("bin/codex.calls")).unwrap(),
        "called\n"
    );
}

#[test]
fn compare_does_not_pool_workers_or_replays_and_reports_partial_pairing() {
    let w = fixture();
    let a = observe(&w, "review-a", "codex", "APPROVE", "-\t-");
    let another = observe(&w, "review-a", "codex", "APPROVE", "-\t-");
    let b = observe(&w, "review-a", "claude", "REQUEST_CHANGES", "-\t-");
    let extra = observe(&w, "review-b", "claude", "REQUEST_CHANGES", "-\t-");
    let (fixed, _) = w.replay("review-a", 0);
    let fixed = entry(&w, &field(&fixed, "attempt"));
    manifest(&w, "a.tsv", &a);
    for (bad, reason) in [
        (another.clone(), "same_worker"),
        (
            format!("{another}{}", b.replace("\t1\t", "\t2\t")),
            "mixed_worker",
        ),
        (
            format!("{b}{}", extra.replace("simulated", "live")),
            "mixed_origin",
        ),
        (format!("{b}{another}"), "duplicate_case"),
        (format!("{b}{extra}"), "unmatched=right case=review-b"),
        (fixed, "fixed_simulation"),
        (b.trim_end().to_owned(), "manifest"),
        (b.replace("\t1\t", "\t0\t"), "manifest"),
        (b.replace(&"a".repeat(64), "PRIVATE_MARKER"), "manifest"),
    ] {
        manifest(&w, "b.tsv", &bad);
        let out = w.invoke(&ARGS, 1);
        assert!(out.contains(reason), "{reason} in {out}");
        if reason == "duplicate_case" {
            assert!(out.contains("manifest=right line=2"));
        }
    }
    let mut args = ARGS;
    args[2] = "qa";
    assert!(w.invoke(&args, 1).contains("wrong_role"));
    for i in [0, 2, 4] {
        let mut args = ARGS;
        args[i + 1] = "--wrong";
        w.invoke(&args, 2);
    }
}

fn model_trial(w: &Workspace, case: &str, requested: &str, reported: &str, exit: i32) -> String {
    let mut args = REVIEW.to_vec();
    args[2] = case;
    args[8] = "claude";
    if !requested.is_empty() {
        args.extend(["--model", requested]);
    }
    let output = format!(
        r#"{{"type":"result","subtype":"success","result":"APPROVE","is_error":false,"modelUsage":{{"{reported}":{{"outputTokens":2}}}},"usage":{{"input_tokens":10,"output_tokens":2}}}}"#
    );
    fs::write(w.0.join("bin/claude.answer"), output).unwrap();
    let preview = w.invoke_mode(&args, 0, "structured");
    let id = field(&preview, "attempt");
    w.invoke_mode(
        &approve(&args, &id, &field(&preview, "approval_sha256")),
        exit,
        "structured",
    );
    entry(w, &id)
}

#[test]
fn compare_requires_the_same_requested_and_verified_model_on_every_trial() {
    let w = fixture();
    let sonnet = "claude-sonnet-4-6";
    let opus = "claude-opus-4-6";
    let a = model_trial(&w, "review-a", sonnet, sonnet, 0);
    let b = model_trial(&w, "review-a", opus, opus, 0);
    manifest(&w, "a.tsv", &a);
    manifest(&w, "b.tsv", &b);
    let models = |text: &str| {
        text.lines()
            .filter_map(|line| line.split_once(" model=").map(|(_, m)| m.to_owned()))
            .collect::<Vec<_>>()
    };
    assert_eq!(models(&w.invoke(&ARGS, 0)), [sonnet, opus]);

    let failed = model_trial(&w, "review-d", sonnet, opus, 1);
    let matched = model_trial(&w, "review-d", opus, opus, 0);
    manifest(&w, "a.tsv", &format!("{a}{failed}"));
    assert_eq!(models(&w.invoke(&ARGS, 1)), ["unverified", opus]);
    manifest(&w, "b.tsv", &format!("{b}{matched}"));
    let summary = w.invoke(&ARGS, 0);
    assert_eq!(models(&summary), ["unverified", opus]);
    assert!(summary.contains("failed=1/2") && summary.contains("verified=1/2"));
    assert_eq!(summary.matches("input_tokens=20(2/2)").count(), 2);
    manifest(&w, "a.tsv", &format!("{failed}{a}"));
    assert_eq!(w.invoke(&ARGS, 0), summary);

    let undeclared = model_trial(&w, "review-a", "", sonnet, 0);
    manifest(&w, "a.tsv", &undeclared);
    manifest(&w, "b.tsv", &b);
    assert_eq!(models(&w.invoke(&ARGS, 0)), ["unverified", opus]);
    let id = b.split('\t').next().unwrap();
    let path =
        w.0.join("target/replays")
            .join(id)
            .join(format!("usage-{id}.tsv"));
    let changed = fs::read_to_string(&path).unwrap().replace(opus, sonnet);
    fs::write(path, changed).unwrap();
    manifest(&w, "b.tsv", &entry(&w, id));
    assert!(w.invoke(&ARGS, 1).contains("stale_usage"));
    assert_eq!(
        fs::read_to_string(w.0.join("bin/claude.calls")).unwrap(),
        "called\n".repeat(5)
    );
}

#[path = "compare/models.rs"]
mod models;

#[test]
fn unavailable_guidance_cannot_be_approved_or_withdrawn() {
    let w = fixture();
    let review = [
        "guidance",
        "--plan",
        ".factory/missing.tsv",
        "--left",
        "a.tsv",
        "--right",
        "b.tsv",
    ];
    let key = "a".repeat(64);
    assert_eq!(w.invoke(&review, 1), "guidance=unavailable\n");
    for flag in ["--approve", "--decline"] {
        let mut args = review.to_vec();
        args.extend([flag, &key]);
        assert_eq!(w.invoke(&args, 1), "guidance=unavailable\n");
    }
    assert_eq!(
        w.invoke(&["guidance", "--project", ".", "--withdraw", &key], 1),
        "guidance=unavailable\n"
    );
    assert!(
        w.invoke(&["guidance", "--project", ".", "--grant", &key], 2)
            .is_empty()
    );
    assert!(!w.0.join(".factory").exists());
}
