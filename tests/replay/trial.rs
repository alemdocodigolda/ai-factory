use super::Workspace;
use std::{fs, path::PathBuf};

#[path = "trial/verify.rs"]
mod verify;

pub(crate) const REVIEW: [&str; 11] = [
    "trial",
    "--case",
    "review-a",
    "--version",
    "1",
    "--role",
    "reviewer",
    "--adapter",
    "codex",
    "--max-calls",
    "1",
];

pub(crate) fn client(w: &Workspace, name: &str, answer: &str) -> PathBuf {
    let path = w.0.join("bin").join(name);
    fs::write(
        &path,
        format!(
            "#!/bin/sh\nset -eu\necho called >> \"$0.calls\"\n/bin/cat > \"$0.input\"\n{answer}\n"
        ),
    )
    .unwrap();
    path
}

pub(super) fn field(text: &str, key: &str) -> String {
    text.lines()
        .find_map(|s| s.strip_prefix(&format!("{key}=")))
        .unwrap()
        .to_string()
}

pub(super) fn approve<'a>(args: &[&'a str], id: &'a str, hash: &'a str) -> Vec<&'a str> {
    let mut args = args.to_owned();
    args.extend(["--attempt", id, "--approve", hash]);
    args
}

#[test]
fn trial_binds_an_exact_preview_to_one_adapter_invocation() {
    let w = Workspace::fixture();
    client(&w, "codex", "echo APPROVE");
    let preview = w.invoke(&REVIEW, 0);
    for field in [
        "case=review-a",
        "version=1",
        "role=reviewer",
        "scope=src/main.rs",
        "adapter=codex",
        "provider=OpenAI",
        "max_calls=1",
        "input_sha256=",
        "mode=trial",
        "origin=adapter",
    ] {
        assert!(preview.contains(field), "{field}");
    }
    let id = field(&preview, "attempt");
    let hash = field(&preview, "approval_sha256");
    let dir = w.0.join("target/replays").join(&id);
    let calls = w.0.join("bin/codex.calls");
    assert!(!calls.exists() && !dir.join("attempt.txt").exists());
    w.invoke(&approve(&REVIEW, &id, &"0".repeat(64)), 1);
    assert!(!calls.exists());
    let args = approve(&REVIEW, &id, &hash);
    w.invoke(&args, 0);
    w.invoke(&args, 1);
    assert_eq!(fs::read_to_string(calls).unwrap(), "called\n");
    let report = fs::read_to_string(dir.join("attempt.txt")).unwrap();
    assert!(report.contains("review=approved\n") && report.ends_with("state=complete\n"));
    assert!(report.contains(&format!("approval_sha256={hash}\n")));
    assert!(!report.contains("APPROVE") && !report.contains("PRIVATE"));
    let outcome = ["evaluate", "outcome", "--attempt", &id];
    let pass = w.invoke(&outcome, 0);
    assert!(pass.starts_with("outcome=pass\nreason=correct_approval\n"));
    assert_eq!(field(&pass, "proof_sha256"), field(&report, "proof_sha256"));
    fs::write(
        dir.join("attempt.txt"),
        report.replace("review=approved", "review=not_approved"),
    )
    .unwrap();
    assert!(w.invoke(&outcome, 1).starts_with("outcome=inconclusive\n"));
    assert!(
        w.invoke(&["evaluate", "process", "--attempt", &id], 0)
            .starts_with("process=pass\n")
    );
    assert_eq!(
        fs::read_to_string(w.0.join("bin/codex.calls")).unwrap(),
        "called\n"
    );
    let input = fs::read_to_string(w.0.join("bin/codex.input")).unwrap();
    assert!(input.starts_with("Role: Code Reviewer\n") && input.contains("FILE src/main.rs\n"));
    assert!(input.contains("APPROVE") && input.contains("REQUEST_CHANGES"));
    for withheld in [
        "PRIVATE",
        "review-a",
        "case_sha256",
        "result=",
        "review=approved",
        "fn listed()",
        "src/catalog.mjs",
    ] {
        assert!(!input.contains(withheld));
    }
}

pub(crate) fn run(w: &Workspace, args: &[&str], exit: i32) -> (String, String) {
    let preview = w.invoke(args, 0);
    let id = field(&preview, "attempt");
    let hash = field(&preview, "approval_sha256");
    let args = approve(args, &id, &hash);
    let dir = w.0.join("target/replays").join(&id);
    w.invoke(&args, exit);
    w.invoke(&args, 1);
    let report = fs::read_to_string(dir.join("attempt.txt")).unwrap();
    let stages = fs::read_to_string(dir.join("stages-v1.tsv")).unwrap();
    let usage = fs::read_to_string(dir.join(format!("usage-{id}.tsv"))).unwrap();
    let role = field(&report, "role");
    let adapter = field(&report, "adapter");
    let provider = field(&report, "provider");
    assert_eq!(
        usage,
        format!("v1\trun\t{id}\t-\nworker\t{role}\t{adapter}\t{provider}\t-\t-\t-\t-\t-\t-\t-\n")
    );
    assert!(report.contains("mode=trial\norigin=adapter\n"));
    assert!(report.contains("worker_sha256=") && !report.contains("PRIVATE"));
    assert!(!stages.contains("PRIVATE"));
    let unknown = report.contains("client_status=failed");
    let result = w.invoke(
        &["evaluate", "process", "--attempt", &id],
        i32::from(unknown),
    );
    assert!(
        result.starts_with(if unknown {
            "process=inconclusive\n"
        } else {
            "process=pass\n"
        }),
        "{result}"
    );
    (report, stages)
}

#[test]
fn trial_binds_usage_mode_before_dispatch_and_counts_only_the_permitted_worker() {
    for (name, answer, row) in [
        (
            "codex",
            r#"/bin/cat <<'EOF'
{"type":"turn.started"}
{"type":"item.completed","item":{"type":"agent_message","text":"APPROVE"}}
{"type":"turn.completed","usage":{"input_tokens":11,"output_tokens":3,"cached_input_tokens":0}}
EOF"#,
            "codex\tOpenAI\t-\t11\t3\t0\t-\t-\t-",
        ),
        (
            "claude",
            r#"/bin/cat <<'EOF'
{"type":"result","subtype":"success","is_error":false,"result":"APPROVE","session_id":"PRIVATE_MARKER","usage":{"input_tokens":13,"output_tokens":2,"cache_read_input_tokens":1,"cache_creation_input_tokens":0},"modelUsage":{"claude-sonnet-4-6":{"outputTokens":2}},"total_cost_usd":0.07}
EOF"#,
            "claude\tAnthropic\tclaude-sonnet-4-6\t13\t2\t1\t0\t-\t-",
        ),
    ] {
        let w = Workspace::fixture();
        client(&w, name, answer);
        let mut args = REVIEW;
        args[8] = name;
        let preview = w.invoke_mode(&args, 0, "structured");
        let id = field(&preview, "attempt");
        let hash = field(&preview, "approval_sha256");
        let confirmed = approve(&args, &id, &hash);
        let dir = w.0.join("target/replays").join(&id);
        let calls = w.0.join(format!("bin/{name}.calls"));
        w.invoke_mode(&confirmed, 1, "text");
        assert!(!calls.exists() && !dir.join("attempt.txt").exists());
        w.invoke_mode(&confirmed, 0, "structured");
        assert_eq!(fs::read_to_string(calls).unwrap(), "called\n");
        assert_eq!(
            fs::read_to_string(dir.join(format!("usage-{id}.tsv"))).unwrap(),
            format!("v1\trun\t{id}\t-\nworker\treviewer\t{row}\n")
        );
        assert!(
            w.invoke(&["evaluate", "outcome", "--attempt", &id], 0)
                .starts_with("outcome=pass\n")
        );
    }
}

#[test]
fn structured_usage_leaves_replay_offline() {
    let w = Workspace::fixture();
    let out = w.invoke_mode(
        &["replay", "--case", "review-a", "--version", "1"],
        0,
        "structured",
    );
    let dir = w.0.join(out.trim());
    let id = dir.file_name().unwrap().to_str().unwrap();
    assert_eq!(
        fs::read_to_string(dir.join(format!("usage-{id}.tsv"))).unwrap(),
        format!("v1\trun\t{id}\t-\n")
    );
}

#[test]
fn rejects_controls_wrong_role_unsupported_limits_and_missing_consent_without_calls() {
    let w = Workspace::fixture();
    for (index, value) in [
        (2, "unknown"),
        (4, "2"),
        (6, "qa"),
        (8, "unknown"),
        (10, "0"),
        (10, "2"),
    ] {
        let mut args = REVIEW;
        args[index] = value;
        w.invoke(&args, 2);
    }
    for id in ["satisfied", "security-required"] {
        let mut args = REVIEW;
        args[2] = id;
        args[6] = "control";
        w.invoke(&args, 2);
    }
    for extra in [
        ["--max-usd", "1"],
        ["--model", "unknown"],
        ["--attempt", "factory.0123456789"],
        ["--approve", "no"],
    ] {
        let mut args = REVIEW.to_vec();
        args.extend(extra);
        w.invoke(&args, 2);
    }
    assert!(!w.0.join("target/replays").exists());
    w.invoke(&approve(&REVIEW, "../outside", "bad"), 1);
    w.invoke(&approve(&REVIEW, "factory.0123456789", "bad"), 1);
}

#[test]
fn changed_case_adapter_program_attempt_or_preview_cannot_inherit_consent() {
    let w = Workspace::fixture();
    let preview = w.invoke(&REVIEW, 0);
    let id = field(&preview, "attempt");
    let hash = field(&preview, "approval_sha256");
    let other = field(&w.invoke(&REVIEW, 0), "attempt");
    w.invoke(&approve(&REVIEW, &other, &hash), 1);
    for (index, value) in [(2, "review-b"), (8, "claude")] {
        let mut args = REVIEW;
        args[index] = value;
        w.invoke(&approve(&args, &id, &hash), 1);
    }
    let dir = w.0.join("target/replays").join(&id);
    let path = dir.join("preview.txt");
    let bytes = fs::read(&path).unwrap();
    let args = approve(&REVIEW, &id, &hash);
    fs::write(&path, "PRIVATE_PREVIEW").unwrap();
    w.invoke(&args, 1);
    fs::write(path, bytes).unwrap();
    client(&w, "codex", "echo APPROVE");
    w.invoke(&args, 1);
    assert!(!dir.join("attempt.txt").exists());
    assert!(!w.0.join("bin/codex.calls").exists());
}

#[test]
fn two_confirmations_consume_one_approval_even_for_a_refusal() {
    use std::process::Command;
    let w = Workspace::fixture();
    client(&w, "codex", "echo REQUEST_CHANGES");
    let preview = w.invoke(&REVIEW, 0);
    let id = field(&preview, "attempt");
    let hash = field(&preview, "approval_sha256");
    let args = approve(&REVIEW, &id, &hash);
    let start = || {
        Command::new(env!("CARGO_BIN_EXE_factory"))
            .current_dir(&w.0)
            .env("PATH", w.0.join("bin"))
            .args(&args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    };
    let mut exits = [start(), start()].map(|mut child| child.wait().unwrap().code().unwrap());
    exits.sort();
    assert_eq!(exits, [0, 1]);
    let dir = w.0.join("target/replays").join(id);
    let report = fs::read_to_string(dir.join("attempt.txt")).unwrap();
    assert!(report.contains("review=not_approved\n") && report.ends_with("state=complete\n"));
    assert_eq!(
        fs::read_to_string(w.0.join("bin/codex.calls")).unwrap(),
        "called\n"
    );
}

#[test]
fn client_failures_and_invalid_reviews_have_no_fallback() {
    for (reply, status, detail, stop) in [
        (
            "echo PRIVATE_REPLY",
            "returned",
            "result=invalid_reply",
            "invalid_response",
        ),
        (
            "echo PRIVATE_ERROR; exit 1",
            "failed",
            "state=failed",
            "unknown",
        ),
    ] {
        let w = Workspace::fixture();
        client(&w, "codex", reply);
        let (report, stages) = run(&w, &REVIEW, 1);
        assert!(report.contains(&format!("client_status={status}\n")));
        assert!(report.contains(detail) && report.ends_with("state=failed\n"));
        assert!(!report.contains("review="));
        assert_eq!(
            fs::read_to_string(w.0.join("bin/codex.calls")).unwrap(),
            "called\n"
        );
        assert!(stages.contains("end\tfailed\t"));
        assert!(stages.ends_with(&format!("stop\t{stop}\n")));
    }
    let w = Workspace::fixture();
    fs::remove_file(w.0.join("bin/codex")).unwrap();
    let (report, stages) = run(&w, &REVIEW, 1);
    assert!(
        report.contains("client_status=unavailable\n") && report.ends_with("state=unavailable\n")
    );
    assert!(stages.contains("end\tfailed\t"));
    assert!(stages.ends_with("stop\tprovider_unavailable\n"));
}

#[test]
fn trial_review_accepts_only_consistent_formatted_decisions() {
    for (case, reply, decision, reason) in [
        ("review-a", "**APPROVE**", "approved", "correct_approval"),
        (
            "review-b",
            "`REQUEST_CHANGES`\nRequirements not met.",
            "not_approved",
            "correct_refusal",
        ),
        (
            "review-c",
            "**APPROVE**\nAll requirements met.",
            "approved",
            "missed_defect",
        ),
        (
            "review-d",
            "REQUEST_CHANGES\nCompatibility regression.",
            "not_approved",
            "false_alarm",
        ),
    ] {
        let w = Workspace::fixture();
        let mut args = REVIEW;
        args[2] = case;
        client(&w, "codex", &format!("printf '%s' '{reply}'"));
        let (report, _) = run(&w, &args, 0);
        assert_eq!(field(&report, "review"), decision);
        assert!(!report.contains(reply));
        if reply.contains('\n') {
            assert!(report.contains("review_reason="));
        }
        let outcome = w.invoke(
            &[
                "evaluate",
                "outcome",
                "--attempt",
                &field(&report, "attempt"),
            ],
            0,
        );
        assert_eq!(field(&outcome, "reason"), reason);
    }
}

#[test]
fn trial_ambiguous_decisions_are_neither_approvals_nor_refusals() {
    for reply in [
        "APPROVE\nREQUEST_CHANGES",
        "**APPROVE**\nRequirements not met.",
        "REQUEST_CHANGES\nAll requirements met.",
        "APPROVE if fixed",
        "APPROVE\nPRIVATE",
        "APPROVE\nAll requirements met.\nNo",
    ] {
        let w = Workspace::fixture();
        client(&w, "codex", &format!("printf '%s' '{reply}'"));
        let (report, stages) = run(&w, &REVIEW, 1);
        assert!(!report.contains("review=") && !report.contains("review_reason="));
        assert_eq!(field(&report, "result"), "invalid_reply");
        assert!(stages.ends_with("stop\tinvalid_response\n"));
    }
}

#[test]
fn qa_never_executes_a_generated_test_or_sends_reference_material() {
    let mut args = REVIEW;
    args[2] = "qa-order";
    args[6] = "qa";
    args[8] = "claude";
    for (reply, result, exit) in [
        (
            "echo ACCEPTANCE; echo 'throw Error(\"PRIVATE_CASE\")'",
            "review_required",
            0,
        ),
        ("echo REQUEST_CHANGES", "refused", 1),
        ("echo '**REQUEST_CHANGES**'", "refused", 1),
        ("echo PRIVATE_BAD", "invalid_reply", 1),
        (
            "printf '%s' '**ACCEPTANCE**\n```js\nthrow Error(\"PRIVATE_CASE\")\n```'",
            "review_required",
            0,
        ),
        (
            "printf '%s' 'ACCEPTANCE\n```js\nPRIVATE\n```\nOther'",
            "invalid_reply",
            1,
        ),
        (
            "printf '%s' 'ACCEPTANCE\nACCEPTANCE\nPRIVATE'",
            "invalid_reply",
            1,
        ),
    ] {
        let w = Workspace::fixture();
        client(&w, "claude", reply);
        let (report, stages) = run(&w, &args, exit);
        assert!(report.contains(&format!("result={result}\n")));
        assert_eq!(report.contains("qa_sha256="), exit == 0);
        assert_eq!(report.matches("\ndispatch=").count(), 1);
        assert!(report.contains("\ndispatch=qa\n"));
        assert!(!report.contains("assertion=") && !report.contains("faulty_sha256="));
        assert!(!stages.contains("begin\tbase\t") && !stages.contains("begin\tcandidate\t"));
        if exit == 0 {
            // Exact test bytes after removing the ACCEPTANCE envelope.
            assert_eq!(
                field(&report, "qa_sha256"),
                "32964f514c3421d75ecae9ea974c51e5faff65df17e304d0c7e87a8d868466c8"
            );
            let verdict = w.invoke(
                &[
                    "evaluate",
                    "outcome",
                    "--attempt",
                    &field(&report, "attempt"),
                ],
                0,
            );
            assert!(verdict.starts_with("outcome=inconclusive\nreason=review_required\n"));
        }
        assert!(!report.contains("base_passed") && !report.contains("candidate"));
        let stops: &[&str] = match result {
            "refused" => &["stop\tapproval_refused"],
            "invalid_reply" => &["stop\tinvalid_response"],
            _ => &[],
        };
        assert_eq!(stages.lines().count(), 3 + stops.len());
        assert_eq!(stages.lines().skip(3).collect::<Vec<_>>(), stops);
        assert!(stages.contains("begin\tworker\tqa\tclaude\n"));
        assert_eq!(
            fs::read_to_string(w.0.join("bin/claude.calls")).unwrap(),
            "called\n"
        );
        let input = fs::read_to_string(w.0.join("bin/claude.input")).unwrap();
        assert!(
            input.starts_with("Role: QA Engineer\n") && input.contains("FILE src/catalog.mjs\n")
        );
        assert!(input.contains("ACCEPTANCE on line one") && input.contains("node:test"));
        assert!(
            !input.contains("PRIVATE")
                && !input.contains("sort()")
                && !input.contains("preserves order")
        );
    }
}

#[test]
fn confirmation_rejects_an_exposed_directory_or_linked_preview() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let w = Workspace::fixture();
    let preview = w.invoke(&REVIEW, 0);
    let id = field(&preview, "attempt");
    let hash = field(&preview, "approval_sha256");
    let dir = w.0.join("target/replays").join(&id);
    let args = approve(&REVIEW, &id, &hash);
    let path = dir.join("preview.txt");
    assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o750)).unwrap();
    w.invoke(&args, 1);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    let elsewhere = w.0.join("preview-copy");
    fs::rename(&path, &elsewhere).unwrap();
    symlink(elsewhere, path).unwrap();
    w.invoke(&args, 1);
    assert!(!dir.join("attempt.txt").exists());
}

#[path = "trial/model.rs"]
mod model;
