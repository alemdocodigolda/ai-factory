use super::{selection::*, *};

const BOTH: &str = "codex@OpenAI,claude@Anthropic";

fn request(slots: &str) -> Vec<&str> {
    vec![
        "swarm",
        "--max-calls",
        "3",
        "--slots",
        slots,
        "--allow",
        BOTH,
        "--limit",
        BOTH,
        "--share-notes",
        "claude@Anthropic",
        "--project",
        ".",
        "--preset",
        "default",
        "--read",
        "src/a.mjs",
        "Review alpha",
        "--read",
        "src/b.mjs",
        "Review beta",
    ]
}

fn setup() -> Project {
    let p = project();
    fs::write(p.0.join("src/a.mjs"), "ALPHA_SOURCE").unwrap();
    fs::write(p.0.join("src/b.mjs"), "BETA_SOURCE").unwrap();
    fs::write(
        p.0.join("bin/codex"),
        r#"#!/bin/sh
set -e
input=$(/bin/cat)
case "$input" in
    *"seat=a"*) seat=a; peer=b;;
    *"seat=b"*) seat=b; peer=a;;
    *) exit 12;;
esac
echo "$seat" >> "$HOME/calls"
printf '%s\n' "$input" > "$HOME/input-$seat"
pwd > "$HOME/dir-$seat"
if [ -n "$PARALLEL" ]; then
    n=0
    while [ ! -f "$HOME/input-$peer" ]; do
        n=$((n+1))
        if [ "$n" -gt 100 ]; then exit 13; fi
        /bin/sleep 0.02
    done
fi
case "$EVENT-$seat" in
    cancel-a) : > "$HOME/.factory/swarm-$HASH.cancel";;
    lost-a) /bin/chmod 600 "$HOME/bin/claude";;
    linked-a) /bin/ln "$HOME/.factory/swarm-$HASH.tsv" "$HOME/other";;
    stale-a) echo changed > "$HOME/src/b.mjs";;
    invalid-a) printf 'APPROVE\nINVALID\nPRIVATE_CONTENT'; exit 0;;
    fail-b) exit 14;;
esac
printf 'APPROVE\nfinding-%s' "$seat"
"#,
    )
    .unwrap();
    p.stub("claude", "printf 'APPROVE\\ncombined findings'");
    p
}

fn evidence(p: &Project, hash: &str) -> String {
    let file = p.0.join(format!(".factory/swarm-{hash}.tsv"));
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let text = read(file);
    for marker in [
        "ALPHA_SOURCE",
        "BETA_SOURCE",
        "Review alpha",
        "Review beta",
        "finding-",
        "combined findings",
        "PRIVATE_CONTENT",
    ] {
        assert!(!text.contains(marker));
    }
    text
}

#[test]
fn swarm_preview_binds_two_isolated_reads_and_a_single_synthesis() {
    let p = setup();
    let args = request("2");
    let out = result(p.cli().arg("preview").args(&args), 0);
    for field in [
        "mode=parallel",
        "calls=3",
        "max_concurrency=2",
        "cost=unknown",
        "seat=a scope=src/a.mjs destination=codex@OpenAI role=engineer",
        "seat=b scope=src/b.mjs destination=codex@OpenAI role=engineer",
        "seat=synthesis scope=notes:a,b destination=claude@Anthropic role=reviewer",
        "access=read-only",
    ] {
        assert!(out.contains(field), "{out}");
    }
    for secret in ["ALPHA_SOURCE", "Review beta", "BETA_SOURCE", "Review alpha"] {
        assert!(!out.contains(secret));
    }
    for marker in ["calls", ".factory"] {
        assert!(!p.0.join(marker).exists());
    }
    let hash = value(&out, "selection_sha256=");
    let done = result(command(&p, hash, &args).env("PARALLEL", "1"), 0);
    assert!(done.contains("coverage=complete calls_started=3"));
    assert!(!done.contains("finding"));
    let calls = read(p.0.join("calls"));
    assert!(matches!(
        calls.as_str(),
        "a\nb\nclaude\n" | "b\na\nclaude\n"
    ));
    let a = read(p.0.join("input-a"));
    let b = read(p.0.join("input-b"));
    let synthesis = read(p.0.join("claude"));
    for (own, other, goal, source) in [
        (&a, &b, "Review alpha", "ALPHA_SOURCE"),
        (&b, &a, "Review beta", "BETA_SOURCE"),
    ] {
        assert!(own.contains("No tools") && own.contains("Never delegate"));
        assert!(!own.contains("PRIVATE_CONTENT"));
        for marker in [goal, source] {
            assert!(own.contains(marker));
            assert!(!other.contains(marker) && !synthesis.contains(marker));
        }
    }
    assert!(synthesis.contains("finding-a") && synthesis.contains("finding-b"));
    assert_ne!(read(p.0.join("dir-a")), read(p.0.join("dir-b")));
    assert_eq!(read(p.0.join("src/a.mjs")), "ALPHA_SOURCE");
    assert_eq!(read(p.0.join("src/b.mjs")), "BETA_SOURCE");
    let summary = p.0.join(format!(".factory/swarm-{hash}.txt"));
    assert_eq!(
        fs::metadata(&summary).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(read(&summary), "combined findings\n");
    let log = evidence(&p, hash);
    assert!(log.contains(&format!("summary_sha256={}", digest(&summary))));
    assert_eq!(log.matches("status=ok").count(), 3);
    result(&mut command(&p, hash, &args), 1);
    assert_eq!(read(p.0.join("calls")), calls);
}

#[test]
fn swarm_one_slot_queues_both_then_synthesises() {
    let p = setup();
    let args = request("1");
    let out = result(p.cli().arg("preview").args(&args), 0);
    assert!(out.contains("mode=sequential") && out.contains("max_concurrency=1"));
    let hash = value(&out, "selection_sha256=");
    result(&mut command(&p, hash, &args), 0);
    assert_eq!(read(p.0.join("calls")), "a\nb\nclaude\n");
    assert!(evidence(&p, hash).contains("coverage=complete calls_started=3"));
}

#[test]
fn swarm_rejects_insufficient_budget_overlap_sharing_and_unseen_inputs() {
    let p = setup();
    let args = request("2");
    let hash = preview(&p, &args);
    for (pos, value) in [
        (1, "--max"),
        (3, "--count"),
        (9, "--share"),
        (11, "--dir"),
        (2, "2"),
        (2, "4"),
        (4, "3"),
        (6, "claude@Anthropic"),
        (8, "codex@OpenAI"),
        (10, "codex@OpenAI"),
        (15, "--write"),
        (18, "--write"),
        (19, "src/a.mjs"),
        (16, "tests/private.mjs"),
        (17, ""),
        (20, "bad\nline"),
    ] {
        let mut changed = args.clone();
        changed[pos] = value;
        result(p.cli().arg("preview").args(&changed), 1);
        result(&mut command(&p, &hash, &changed), 1);
    }
    for (pos, value) in [
        (4, "1"),
        (14, "full"),
        (20, "Different"),
        (6, "claude@Anthropic,codex@OpenAI"),
    ] {
        let mut changed = args.clone();
        changed[pos] = value;
        result(&mut command(&p, &hash, &changed), 1);
    }
    fs::write(p.0.join("src/a.mjs"), "ALPHA_SOURCE changed").unwrap();
    result(&mut command(&p, &hash, &args), 1);
    for marker in ["calls", ".factory"] {
        assert!(!p.0.join(marker).exists());
    }
}

#[test]
fn swarm_stops_the_queue_on_cancellation_lost_eligibility_or_invalid_results() {
    for (event, status, calls) in [
        ("cancel", "cancelled", "a\n"),
        ("lost", "ineligible", "a\n"),
        ("stale", "ineligible", "a\n"),
        ("linked", "ineligible", "a\n"),
        ("invalid", "invalid_result", "a\n"),
        ("fail", "failed", "a\nb\n"),
    ] {
        let p = setup();
        let args = request("1");
        let hash = preview(&p, &args);
        let done = result(
            command(&p, &hash, &args)
                .env("EVENT", event)
                .env("HASH", &hash),
            1,
        );
        let coverage = format!(
            "coverage=incomplete calls_started={}",
            calls.lines().count()
        );
        assert!(done.contains(&coverage), "{event} {done}");
        let log = evidence(&p, &hash);
        assert!(
            log.contains(&coverage) && log.contains(&format!("status={status}")),
            "{log}"
        );
        assert_eq!(read(p.0.join("calls")), calls);
        assert!(!p.0.join(format!(".factory/swarm-{hash}.txt")).exists());
    }
}

#[test]
fn swarm_accounts_for_both_in_flight_without_synthesis_after_bad_input() {
    let p = setup();
    let args = request("2");
    let hash = preview(&p, &args);
    result(
        command(&p, &hash, &args)
            .env("PARALLEL", "1")
            .env("EVENT", "invalid"),
        1,
    );
    let log = evidence(&p, &hash);
    for field in [
        "seat=a started=1 status=invalid_result",
        "seat=b started=1 status=ok",
        "seat=synthesis started=0 status=skipped",
        "coverage=incomplete calls_started=2",
    ] {
        assert!(log.contains(field), "{log}");
    }
    assert!(!p.0.join("claude").exists());
}

#[test]
fn swarm_caps_utf8_goals_and_binds_an_explicit_retry() {
    let p = setup();
    let mut args = request("1");
    let exactly = "é".repeat(1000);
    args[17] = &exactly;
    let first = preview(&p, &args);
    let long = format!("{exactly}a");
    args[17] = &long;
    result(p.cli().arg("preview").args(&args), 1);
    args[17] = &exactly;
    args.splice(9..9, ["--attempt", "new-1"]);
    assert_ne!(preview(&p, &args), first);
    result(&mut command(&p, &first, &args), 1);
    args[10] = "../private";
    result(p.cli().arg("preview").args(&args), 1);
    assert!(!p.0.join("calls").exists());
}

#[test]
fn swarm_requires_both_roles_and_approves_their_private_guidance() {
    let p = setup();
    let mut args = request("1");
    args[13] = "--team";
    args[14] = "team";
    let team = p.0.join("team");
    let engineer = "engineer dev codex | PRIVATE_HINT";
    let reviewer = "reviewer check claude | Review evidence";
    for missing in [engineer, reviewer] {
        fs::write(&team, missing).unwrap();
        result(p.cli().arg("preview").args(&args), 1);
    }
    let members = format!("{engineer}\n{reviewer}");
    fs::write(&team, &members).unwrap();
    let approved = preview(&p, &args);
    fs::write(&team, members.replace("PRIVATE_HINT", "changed")).unwrap();
    result(&mut command(&p, &approved, &args), 1);
    assert!(!p.0.join("calls").exists());
    fs::write(&team, &members).unwrap();
    result(&mut command(&p, &approved, &args), 0);
    let reviewer = read(p.0.join("claude"));
    assert!(reviewer.contains("Review evidence") && !reviewer.contains("PRIVATE_HINT"));
    for input in ["input-a", "input-b"] {
        let text = read(p.0.join(input));
        assert!(text.contains("PRIVATE_HINT") && !text.contains("Review evidence"));
        assert!(text.contains("Skill ponytail (v1)") && text.contains("Skill ub-mode (v1)"));
    }
    assert!(!evidence(&p, &approved).contains("PRIVATE_HINT"));
}

#[test]
fn swarm_cancel_before_dispatch_or_during_synthesis_keeps_no_summary() {
    for late in [false, true] {
        let p = setup();
        p.stub(
            "claude",
            r#": > "$HOME/.factory/swarm-$HASH.cancel"
printf 'APPROVE\ncombined findings'"#,
        );
        let args = request("1");
        let hash = preview(&p, &args);
        let dir = p.0.join(".factory");
        if !late {
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join(format!("swarm-{hash}.cancel")), "").unwrap();
        }
        let done = result(command(&p, &hash, &args).env("HASH", &hash), 1);
        let calls = if late { 3 } else { 0 };
        assert!(done.contains(&format!("coverage=incomplete calls_started={calls}")));
        let log = evidence(&p, &hash);
        assert!(log.contains("status=cancelled"));
        assert!(!dir.join(format!("swarm-{hash}.txt")).exists());
    }
}

#[test]
fn swarm_client_spawn_failure_starts_zero_calls() {
    let p = setup();
    fs::write(p.0.join("bin/codex"), "#!/missing/interpreter\n").unwrap();
    let args = request("1");
    let hash = preview(&p, &args);
    result(&mut command(&p, &hash, &args), 1);
    let log = evidence(&p, &hash);
    assert!(log.contains("seat=a started=0 status=unavailable"), "{log}");
    assert!(log.contains("coverage=incomplete calls_started=0"));
    assert!(!p.0.join("calls").exists());
}

#[test]
fn swarm_structured_clients_use_the_same_note_contract() {
    let p = setup();
    p.stub("codex",r#"printf '%s\n' '{"type":"item.completed","item":{"type":"agent_message","text":"APPROVE\nnote\n"}}' '{"type":"turn.completed"}'"#);
    p.stub("claude",r#"printf '%s' '{"type":"result","subtype":"success","is_error":false,"result":"APPROVE\ncombined\n"}'"#);
    let args = request("1");
    let out = result(
        p.cli()
            .arg("preview")
            .args(&args)
            .env("FACTORY_USAGE", "structured"),
        0,
    );
    let hash = value(&out, "selection_sha256=");
    result(&mut command(&p, hash, &args), 1);
    result(
        command(&p, hash, &args).env("FACTORY_USAGE", "structured"),
        0,
    );
    assert_eq!(read(p.0.join("calls")), "codex\ncodex\nclaude\n");
    assert_eq!(
        read(p.0.join(format!(".factory/swarm-{hash}.txt"))),
        "combined\n"
    );
}
