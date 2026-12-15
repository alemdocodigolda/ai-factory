use super::*;

const SONNET: &str = "claude-sonnet-4-6";
const OPUS: &str = "claude-opus-4-6";
const HAIKU: &str = "claude-haiku-4-5-20251001";

fn selection(model: &str) -> Vec<&str> {
    let mut args = REVIEW.to_vec();
    args[8] = "claude";
    args.extend(["--model", model]);
    args
}

fn fake(w: &Workspace, models: &str) {
    let output = format!(
        r#"printf '%s\n' "$@" > "$0.args"
/bin/cat <<'EOF'
{{"type":"result","subtype":"success","is_error":false,"result":"APPROVE","session_id":"PRIVATE_MARKER","api_key":"PRIVATE_SECRET","usage":{{"input_tokens":10,"output_tokens":2}},"modelUsage":{models}}}
EOF"#
    );
    client(w, "claude", &output);
}

#[test]
fn approved_model_changes_only_worker_arguments_and_matches_the_report() {
    for model in [SONNET, OPUS, HAIKU] {
        let w = Workspace::fixture();
        fake(&w, &format!(r#"{{"{model}":{{"outputTokens":2}}}}"#));
        let args = selection(model);
        let preview = w.invoke_mode(&args, 0, "structured");
        let id = field(&preview, "attempt");
        let hash = field(&preview, "approval_sha256");
        let dir = w.0.join("target/replays").join(&id);
        assert_eq!(field(&preview, "requested_model"), model);
        assert!(!w.0.join("bin/claude.calls").exists());
        let approved = approve(&args, &id, &hash);
        w.invoke_mode(&approved, 0, "structured");
        w.invoke_mode(&approved, 1, "structured");
        assert_eq!(
            fs::read_to_string(w.0.join("bin/claude.calls")).unwrap(),
            "called\n"
        );
        assert_eq!(
            fs::read_to_string(w.0.join("bin/claude.args")).unwrap(),
            format!(
                "--print\n--restricted\n--safe-mode\n--disable-slash-commands\n--strict-mcp-config\n--no-session-persistence\n--system-prompt-snapshot\noff\n--input-format\ntext\n--output-format\njson\n--model\n{model}\n--permission-mode\ndontAsk\n--tools\n\n"
            )
        );
        let input = fs::read_to_string(w.0.join("bin/claude.input")).unwrap();
        assert!(input.starts_with("Role: Code Reviewer\n") && input.contains("FILE src/main.rs\n"));
        assert!(!input.contains(model) && !input.contains("PRIVATE"));
        let report = fs::read_to_string(dir.join("attempt.txt")).unwrap();
        assert_eq!(field(&report, "requested_model"), model);
        assert_eq!(field(&report, "reported_model"), model);
        assert_eq!(field(&report, "model_verification"), "verified");
        assert!(!report.contains("PRIVATE") && !report.contains("APPROVE"));
        assert_eq!(
            fs::read_to_string(dir.join(format!("usage-{id}.tsv"))).unwrap(),
            format!(
                "v1\trun\t{id}\t-\nworker\treviewer\tclaude\tAnthropic\t{model}\t10\t2\t-\t-\t-\t-\n"
            )
        );
        assert!(
            w.invoke(&["evaluate", "outcome", "--attempt", &id], 0)
                .starts_with("outcome=pass\n")
        );
    }
}

#[test]
fn rejects_aliases_malformed_models_and_unsupported_adapters_before_dispatch() {
    let w = Workspace::fixture();
    for invalid in [
        "",
        "sonnet",
        "claude-haiku-4-5",
        "claude-haiku-4-5-20261111",
        "claude-sonnet-4-6[1m]",
        "claude-sonnet-4-6\n",
        "--help",
        "claude-opus-4-6 --tools Bash",
    ] {
        w.invoke_mode(&selection(invalid), 2, "structured");
    }
    let mut args = selection(SONNET);
    w.invoke_mode(&args, 1, "text");
    args[8] = "codex";
    w.invoke_mode(&args, 2, "structured");
    args[8] = "claude";
    args.extend(["--model", OPUS]);
    w.invoke_mode(&args, 2, "structured");
    assert!(!w.0.join("target/replays").exists());
}

#[test]
fn switching_model_mode_or_command_cannot_reuse_trial_approval() {
    let w = Workspace::fixture();
    fake(&w, r#"{"claude-sonnet-4-6":{"outputTokens":2}}"#);
    let args = selection(SONNET);
    let other = selection(OPUS);
    let preview = w.invoke_mode(&args, 0, "structured");
    let changed = w.invoke_mode(&other, 0, "structured");
    let id = field(&preview, "attempt");
    let hash = field(&preview, "approval_sha256");
    for name in [
        "configuration_sha256",
        "case_sha256",
        "input_sha256",
        "base_sha256",
        "acceptance_sha256",
    ] {
        assert_eq!(field(&preview, name), field(&changed, name));
    }
    assert_ne!(
        field(&preview, "worker_sha256"),
        field(&changed, "worker_sha256")
    );
    let plain = &args[..REVIEW.len()];
    let default = w.invoke_mode(plain, 0, "structured");
    assert!(!default.contains("requested_model="));
    assert_ne!(
        field(&preview, "worker_sha256"),
        field(&default, "worker_sha256")
    );
    w.invoke_mode(&approve(&other, &id, &hash), 1, "structured");
    w.invoke_mode(&approve(plain, &id, &hash), 1, "structured");
    w.invoke_mode(&approve(&args, &id, &hash), 1, "text");
    w.invoke(
        &[
            "run",
            "--project",
            ".",
            "--preset",
            "full",
            "--plan",
            &id,
            "--approve",
            &hash,
        ],
        1,
    );
    w.invoke_mode(
        &[
            "run",
            "--project",
            ".",
            "--preset",
            "full",
            "--plan",
            &id,
            "--approve",
            &hash,
            "--model",
            SONNET,
        ],
        2,
        "structured",
    );
    assert!(!w.0.join("bin/claude.calls").exists());
    assert!(
        !w.0.join("target/replays")
            .join(id)
            .join("attempt.txt")
            .exists()
    );
}

#[test]
fn unverified_model_stops_before_review_and_keeps_usage() {
    for (models, reported) in [
        (r#"{"claude-opus-4-6":{"outputTokens":2}}"#, OPUS),
        ("null", "-"),
        (r#"{"sonnet":{}}"#, "-"),
        (r#"{"claude-sonnet-4-6":{},"claude-opus-4-6":{}}"#, "-"),
        (r#"{"claude-sonnet-4-6":{},"claude-sonnet-4-6":{}}"#, "-"),
    ] {
        let w = Workspace::fixture();
        fake(&w, models);
        let args = selection(SONNET);
        let preview = w.invoke_mode(&args, 0, "structured");
        let id = field(&preview, "attempt");
        let hash = field(&preview, "approval_sha256");
        let approved = approve(&args, &id, &hash);
        w.invoke_mode(&approved, 1, "structured");
        w.invoke_mode(&approved, 1, "structured");
        let dir = w.0.join("target/replays").join(&id);
        let report = fs::read_to_string(dir.join("attempt.txt")).unwrap();
        assert_eq!(field(&report, "requested_model"), SONNET);
        assert_eq!(field(&report, "reported_model"), reported);
        assert_eq!(field(&report, "model_verification"), "unverified");
        assert_eq!(field(&report, "state"), "failed");
        assert!(!report.contains("review=") && !report.contains("PRIVATE"));
        assert_eq!(
            fs::read_to_string(dir.join(format!("usage-{id}.tsv"))).unwrap(),
            format!(
                "v1\trun\t{id}\t-\nworker\treviewer\tclaude\tAnthropic\t{reported}\t10\t2\t-\t-\t-\t-\n"
            )
        );
        assert!(
            w.invoke(&["evaluate", "outcome", "--attempt", &id], 1)
                .starts_with("outcome=inconclusive\n")
        );
        assert!(
            w.invoke(&["evaluate", "process", "--attempt", &id], 0)
                .starts_with("process=pass\nreason=handled_stop\n")
        );
        assert_eq!(
            fs::read_to_string(w.0.join("bin/claude.calls")).unwrap(),
            "called\n"
        );
    }
}
