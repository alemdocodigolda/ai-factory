use super::*;

fn decode(id: &str, success: bool, raw: &str) -> io::Result<Reply> {
    super::decode(id, success, raw, false)
}

#[test]
fn exact_answers_preserve_bytes_only_on_a_successful_envelope() {
    let raw =
        r#"{"type":"result","subtype":"success","is_error":false,"result":"ACCEPTANCE\nok\n"}"#;
    let exact = |success, raw: &str| super::decode("claude", success, raw, true).unwrap().answer;
    assert_eq!(
        decode("claude", true, raw).unwrap().answer.unwrap(),
        "ACCEPTANCE\nok"
    );
    assert_eq!(exact(true, raw).unwrap(), "ACCEPTANCE\nok\n");
    assert!(exact(false, raw).is_err());
    assert!(exact(true, &raw.replace("false", "true")).is_err());
}

const CODEX: &str = r#"{"type":"turn.started"}
{"type":"item.completed","item":{"type":"agent_message","text":"\u0061ç\u00e3o \ud83c\udf1f\nmodel_id=PRIVATE\ninput_tokens=79"}}
{"type":"turn.completed","usage":{"input_tokens":3,"input\u005ftokens":4,"output_tokens":0,"cached_input_tokens":1}}"#;

#[test]
fn usage_ignores_duplicate_counts_and_never_promotes_answer_text() {
    let reply = decode("codex", true, CODEX).unwrap();
    assert_eq!(
        reply.answer.unwrap(),
        "ação 🌟\nmodel_id=PRIVATE\ninput_tokens=79"
    );
    assert_eq!(reply.fields, "ok\noutput_tokens=0\ncached_input_tokens=1");
    let changed = CODEX.replace("\"usage\":", "\"usage\":{\"output_tokens\":42},\"usage\":");
    assert_eq!(decode("codex", true, &changed).unwrap().fields, "ok");
    let reply = decode("codex", false, CODEX).unwrap();
    assert!(reply.answer.is_err());
    assert_eq!(reply.fields, "ok\noutput_tokens=0\ncached_input_tokens=1");
}

#[test]
fn usage_requires_one_unambiguous_result_and_preserves_known_fields_on_failure() {
    let event = r#"{"type":"result","subtype":"success","is_error":false,"result":"APPROVE","usage":{"input_tokens":false,"output_tokens":"7","cache_read_input_tokens":2.5,"cache_creation_input_tokens":0},"modelUsage":{"claude-haiku-4-5-20251001":{"inputTokens":0}},"total_cost_usd":0.0}"#;
    let reply = decode("claude", true, event).unwrap();
    assert_eq!(reply.answer.unwrap(), "APPROVE");
    assert_eq!(
        reply.fields,
        "ok\ncache_creation_input_tokens=0\nmodel_id=claude-haiku-4-5-20251001"
    );
    for broken in [
        event.replace("false", "true"),
        event.replace("success", "error_max_turns"),
        event.replace(
            "\"result\":\"APPROVE\"",
            "\"result\":\"APPROVE\",\"result\":\"PRIVATE\"",
        ),
    ] {
        let reply = decode("claude", true, &broken).unwrap();
        assert!(reply.answer.is_err());
        assert!(reply.fields.contains("cache_creation_input_tokens=0"));
    }
    for subtype in ["error_during_execution", "error_max_budget_usd"] {
        let reply = decode("claude", true, &event.replace("success", subtype)).unwrap();
        assert!(reply.answer.is_err());
        assert!(!reply.fields.contains("tokens="));
    }
    for invalid in [
        event.replace("claude-haiku-4-5-20251001", "PRIVATE"),
        event.replace("claude-haiku-4-5-20251001", "claude-haiku-4-5-latest"),
        event.replace(
            "claude-haiku-4-5-20251001",
            "claude-haiku-4-5\\ninput_tokens=456",
        ),
        event.replace("{\"inputTokens\":0}", "null"),
        event.replace(
            "\"modelUsage\":{",
            "\"modelUsage\":{\"claude-haiku-4-5-20251001\":{},",
        ),
        event.replace(
            "\"modelUsage\":{",
            "\"modelUsage\":{\"claude-sonnet-4-6\":{},",
        ),
    ] {
        let reply = decode("claude", true, &invalid).unwrap();
        assert_eq!(reply.answer.unwrap(), "APPROVE");
        assert_eq!(reply.fields, "ok\ncache_creation_input_tokens=0");
    }
}

#[test]
fn structured_usage_refuses_malformed_oversized_and_multi_turn_payloads() {
    for raw in [
        "PRIVATE".to_owned(),
        CODEX.replace("turn.completed", "turn.failed"),
        CODEX.replace("turn.started", "error"),
        CODEX.replace("turn.started", "turn.completed"),
        CODEX.replace("turn.started", "turn.started\"}\n{\"type\":\"turn.started"),
        CODEX.replace("3,", "NaN,"),
        CODEX.repeat(2),
        CODEX.to_owned() + "\nPRIVATE",
    ] {
        assert!(decode("codex", true, &raw).is_err());
    }
    let raw = format!(
        r#"{{"type":"result","subtype":"success","is_error":false,"result":"ok"}}{}"#,
        " ".repeat(2 * 1024 * 1024)
    );
    let at = &raw[..2 * 1024 * 1024];
    assert_eq!(decode("claude", true, at).unwrap().answer.unwrap(), "ok");
    assert!(decode("claude", true, &raw).is_err());
    for input in [
        "APPROVE",
        r#"{"type":"assistant"}"#,
        r#"{"type":"result"}{}"#,
    ] {
        assert!(decode("claude", true, input).is_err());
    }
    let missing = decode(
        "codex",
        true,
        r#"{"type":"turn.completed","usage":{"output_tokens":42}}"#,
    )
    .unwrap();
    assert!(missing.answer.is_err());
    assert_eq!(missing.fields, "failed\noutput_tokens=42");
}

#[test]
fn structured_usage_does_not_add_flags_to_unsupported_clients() {
    for id in ["codex", "claude", "other"] {
        let agent = Adapter {
            id,
            provider: "test",
            args: &["--input-format", "text"],
        };
        assert!(arguments(&agent, None).is_err());
    }
}

#[test]
fn trial_model_arguments_refuse_noncanonical_choices_at_the_client_boundary() {
    for adapter in crate::bootstrap::AGENTS {
        assert!(arguments(adapter, Some("--tools")).is_err());
        assert_eq!(
            arguments(adapter, Some("claude-opus-4-6")).is_ok(),
            adapter.id == "claude"
        );
    }
}
