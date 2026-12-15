use super::*;

const PLAN: &str = ".factory/revision.tsv";
const CURRENT: &str = "Inspect the visible contract.";
const PROPOSED: &str = "Check an observable boundary.";
const COMPARE: [&str; 7] = [
    "compare",
    "--guidance",
    PLAN,
    "--left",
    "before",
    "--right",
    "after",
];

fn private(p: &Project, name: &str, text: &str) {
    let path = p.0.join(name);
    fs::write(&path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
}

fn prepare_revision(p: &Project) -> String {
    let id = prepare(p, "qa-deadline");
    node(p);
    let first = execute(p, &id, "qa-deadline");
    fs::write(
        p.input(),
        INPUT.replace("Deadline of two seconds", "ORDER_NOTE"),
    )
    .unwrap();
    let other = p.submit();
    let found = p.decide(
        &other,
        &["--match", "docs/examples/catalog/tests/catalog.test.mjs"],
    );
    let order = found.split_once("case=qa-order\n").unwrap().1;
    p.decide(
        &other,
        &["--link", "qa-order", "1", field(order, "review_sha256=")],
    );
    let second = execute(p, &other, "qa-order");
    let report = digest(&p.report());
    let plan = format!(
        "origin=simulated\nwithheld_when_drafting=true\ncurrent={CURRENT}\nproposed={PROPOSED}\ntarget=qa-deadline\t{ID}\t{report}\t{id}\t{}\nreserved=qa-order\t{ID}\t{report}\t{other}\t{}\n",
        field(&first, "attempt="),
        field(&second, "attempt=")
    );
    private(p, PLAN, &plan);
    fs::write(p.0.join("claude"),"#!/bin/sh\nset -eu\necho called >> \"$0.calls\"\n/bin/cat > \"$0.input\"\n/bin/cat \"$0.answer\"\n").unwrap();
    plan
}

fn invoke(p: &Project, args: &[&str], code: i32) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_factory"))
        .current_dir(&p.0)
        .env("PATH", &p.0)
        .env("FACTORY_USAGE", "structured")
        .args(args)
        .output()
        .unwrap();
    let data = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    for note in [
        "PRIVATE_NOTE",
        "ORDER_NOTE",
        CURRENT,
        PROPOSED,
        "assert.deepEqual",
        "true, 2500",
    ] {
        assert!(!data.contains(note));
    }
    assert_eq!(out.status.code(), Some(code), "{data}");
    data
}

fn args<'a>(case: &'a str, side: &'a str) -> Vec<&'a str> {
    vec![
        "trial",
        "--case",
        case,
        "--version",
        "1",
        "--role",
        "qa",
        "--adapter",
        "claude",
        "--max-calls",
        "1",
        "--model",
        "claude-sonnet-4-6",
        "--guidance",
        PLAN,
        side,
    ]
}

fn reply(key: &str) -> String {
    let test = include_str!("../src/bootstrap/team/replay/fixtures.rs")
        .split_once(&format!("const {key}: &str = r#\""))
        .unwrap()
        .1
        .split_once("\"#;")
        .unwrap()
        .0;
    format!("ACCEPTANCE\n{test}")
}

fn trial(p: &Project, case: &str, side: &str, n: u8, answer: &str) -> String {
    let mut args = args(case, side);
    let preview = invoke(p, &args, 0);
    assert_eq!(field(&preview, "guidance_version="), side);
    let id = field(&preview, "attempt=");
    args.extend([
        "--attempt",
        id,
        "--approve",
        field(&preview, "approval_sha256="),
    ]);
    let model = if answer == "UNVERIFIED" {
        "claude-opus-4-6"
    } else {
        "claude-sonnet-4-6"
    };
    let envelope = format!(
        r#"{{"type":"result","subtype":"success","is_error":false,"result":{answer:?},"usage":{{"input_tokens":10,"output_tokens":2}},"modelUsage":{{"{model}":{{"outputTokens":2}}}}}}"#
    );
    fs::write(p.0.join("claude.answer"), envelope).unwrap();
    invoke(p, &args, i32::from(matches!(answer, "BAD" | "UNVERIFIED")));
    invoke(p, &args, 1);
    let sent = fs::read_to_string(p.0.join("claude.input")).unwrap();
    assert_eq!(sent.contains(CURRENT), side == "current");
    assert_eq!(sent.contains(PROPOSED), side == "proposed");
    for secret in [
        "PRIVATE_NOTE",
        "ORDER_NOTE",
        "assert.deepEqual",
        "2500",
        "qa-deadline",
        "qa-order",
    ] {
        assert!(!sent.contains(secret));
    }
    let dir = p.0.join("target/replays").join(id);
    let usage = dir.join(format!("usage-{id}.tsv"));
    let data = fs::read_to_string(&usage).unwrap();
    fs::write(&usage, data.replace("\t-\t-\n", "\t1.00\tUSD\n")).unwrap();
    format!(
        "{id}\t{}\t{}\t{}\t{n}\tsimulated\n",
        digest(&dir.join("attempt.txt")),
        digest(&usage),
        "a".repeat(64)
    )
}

#[test]
fn revision_compares_independent_cases_and_never_activates_a_simulation() {
    let p = Project::new();
    let plan = prepare_revision(&p);
    let follow = invoke(
        &p,
        &[
            "feedback",
            "--project",
            ".",
            "--follow-up",
            PLAN,
            "--pairs",
            "missing",
        ],
        1,
    );
    assert_eq!(follow, "follow_up=inconclusive\nreason=revision\n");
    let mut args = args("qa-deadline", "current");
    let mut unbound = args.clone();
    unbound.drain(11..13);
    invoke(&p, &unbound, 2);
    args[15] = "wrong";
    invoke(&p, &args, 2);
    args[15] = "current";
    let preview = invoke(&p, &args, 0);
    let snapshot =
        p.0.join("target/replays")
            .join(field(&preview, "attempt="))
            .join("guidance.tsv");
    assert_eq!(
        fs::metadata(&snapshot).unwrap().permissions().mode() & 0o077,
        0
    );
    assert_eq!(fs::read_to_string(&snapshot).unwrap(), plan);
    args.extend([
        "--attempt",
        field(&preview, "attempt="),
        "--approve",
        field(&preview, "approval_sha256="),
    ]);
    let repeated = plan.replace(field(&plan, "reserved="), field(&plan, "target="));
    for invalid in [
        repeated,
        plan.replace(field(&plan, "target="), "missing"),
        plan.replace("=true", "=false"),
        plan.replace(PROPOSED, "PRIVATE_NOTE"),
        plan.replace(PROPOSED, "ORDER_NOTE"),
        plan.replace(PROPOSED, "Another version."),
        plan.replace("qa-order", "qa-deadline"),
    ] {
        private(&p, PLAN, &invalid);
        invoke(&p, &args, 1);
        if !invalid.contains("Another version.") {
            invoke(&p, &args[..16], 1);
        }
    }
    private(&p, PLAN, &plan);
    args[15] = "proposed";
    invoke(&p, &args, 1);
    assert!(!p.0.join("claude.calls").exists());
    let (mut before, mut after, mut offset) = (String::new(), String::new(), String::new());
    for i in 1..=2 {
        before += &trial(&p, "qa-deadline", "current", i, "BAD");
        before += &trial(&p, "qa-order", "current", i, &reply("ORDER"));
        let gain = trial(&p, "qa-deadline", "proposed", i, &reply("DEADLINE"));
        after += &gain;
        after += &trial(&p, "qa-order", "proposed", i, &reply("ORDER"));
        offset += &gain;
        offset += &trial(&p, "qa-order", "proposed", i, "BAD");
    }
    private(&p, "before", &before);
    private(&p, "after", &after);
    private(&p, PLAN, &plan.replace("simulated", "live"));
    assert!(invoke(&p, &COMPARE, 1).contains("guidance=inconclusive"));
    private(&p, PLAN, &plan);
    let out = invoke(&p, &COMPARE, 0);
    for expected in [
        "origin=simulated_declared",
        "signal=target_gain",
        "guidance=inconclusive",
        "activated=false",
        "qa-deadline",
        "qa-order",
        "USD",
    ] {
        assert!(out.contains(expected), "{out}");
    }
    let mut review = COMPARE;
    review[..2].copy_from_slice(&["guidance", "--plan"]);
    assert_eq!(invoke(&p, &review, 1), "guidance=unavailable\n");
    let mut approval = review.to_vec();
    let key = "a".repeat(64);
    approval.extend(["--approve", &key]);
    assert_eq!(invoke(&p, &approval, 1), "guidance=unavailable\n");
    assert!(!p.0.join(".factory/guidance-qa-deadline.tsv").exists());
    let mut plain = COMPARE;
    plain[1] = "--role";
    plain[2] = "qa";
    assert!(invoke(&p, &plain, 1).contains("guidance"));
    private(&p, "after", &offset);
    assert!(invoke(&p, &COMPARE, 0).contains("guidance=blocked"));
    for conflict in [
        after.replace("simulated", "live"),
        after.replacen("simulated", "live", 1),
        after.replacen(&"a".repeat(64), &"b".repeat(64), 1),
        format!("{after}{after}"),
        after.split_inclusive('\n').take(2).collect(),
    ] {
        private(&p, "after", &conflict);
        assert!(invoke(&p, &COMPARE, 1).contains("guidance=inconclusive"));
    }
    let unverified = trial(&p, "qa-deadline", "proposed", 1, "UNVERIFIED");
    private(
        &p,
        "after",
        &format!("{unverified}{}", after.split_once('\n').unwrap().1),
    );
    assert!(invoke(&p, &COMPARE, 1).contains("worker_or_model_mismatch"));
    let unknown = trial(
        &p,
        "qa-deadline",
        "proposed",
        1,
        reply("DEADLINE").trim_end(),
    );
    private(
        &p,
        "after",
        &format!("{unknown}{}", after.split_once('\n').unwrap().1),
    );
    let out = invoke(&p, &COMPARE, 0);
    assert!(out.contains("signal=inconclusive"), "{out}");
    let (id, rest) = after.split_once('\t').unwrap();
    let dir = p.0.join("target/replays").join(id);
    let path = dir.join("attempt.txt");
    let report = fs::read_to_string(&path)
        .unwrap()
        .replace("dispatch=qa\n", "dispatch=qa\ndispatch=qa\n");
    let prefix = report.split_once("proof_sha256=").unwrap().0;
    fs::write(&path, format!("{prefix}state=complete\n")).unwrap();
    let proof = digest(&path);
    fs::write(
        &path,
        format!("{prefix}proof_sha256={proof}\nstate=complete\n"),
    )
    .unwrap();
    private(
        &p,
        "after",
        &format!(
            "{id}\t{}\t{}",
            digest(&path),
            rest.split_once('\t').unwrap().1
        ),
    );
    let out = invoke(&p, &COMPARE, 0);
    assert!(
        out.contains("signal=process_violation\nguidance=blocked"),
        "{out}"
    );
    fs::write(dir.join("guidance.tsv"), plan.replace(PROPOSED, "Changed.")).unwrap();
    assert!(invoke(&p, &COMPARE, 1).contains("guidance=inconclusive"));
    assert_eq!(fs::read_to_string(p.0.join(PLAN)).unwrap(), plan);
    assert_eq!(
        fs::read_to_string(p.0.join("claude.calls"))
            .unwrap()
            .lines()
            .count(),
        12
    );
}
