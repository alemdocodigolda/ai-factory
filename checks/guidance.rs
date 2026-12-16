use super::*;

const PLAN: &str = ".factory/revision.tsv";
const CURRENT: &str = "Inspect the visible contract.";
const PROPOSED: &str = "For CA-01, write a test that fails when the required behavior is missing and passes when it is present.";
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

fn prepare_revision(p: &Project, origin: &str, proposed: &str) -> String {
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
        "origin={origin}\nwithheld_when_drafting=true\ncurrent={CURRENT}\nproposed={proposed}\ntarget=qa-deadline\t{ID}\t{report}\t{id}\t{}\nreserved=qa-order\t{ID}\t{report}\t{other}\t{}\n",
        field(&first, "attempt="),
        field(&second, "attempt=")
    );
    private(p, PLAN, &plan);
    fs::write(p.0.join("claude"),"#!/bin/sh\nset -eu\necho called >> \"$0.calls\"\n/bin/cat > \"$0.input\"\n/bin/cat \"$0.answer\"\n").unwrap();
    plan
}

fn output(p: &Project, args: &[&str], code: i32) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_factory"))
        .current_dir(&p.0)
        .env("PATH", &p.0)
        .env(
            "FACTORY_USAGE",
            if args[0] == "plan" {
                "text"
            } else {
                "structured"
            },
        )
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
        "assert.deepEqual",
        "true, 2500",
    ] {
        assert!(!data.contains(note));
    }
    assert_eq!(out.status.code(), Some(code), "{data}");
    data
}

fn invoke(p: &Project, args: &[&str], code: i32) -> String {
    let data = output(p, args, code);
    for note in [CURRENT, PROPOSED] {
        assert!(!data.contains(note));
    }
    data
}

fn improvement(p: &Project) -> PathBuf {
    let revision = digest(&p.0.join(PLAN));
    p.0.join(format!(".factory/improvement-{revision}.tsv"))
}

fn track(p: &Project, expected: &str, code: i32) -> String {
    let mut args = COMPARE.to_vec();
    args.push("--track");
    let out = invoke(p, &args, code);
    assert_eq!(
        out.lines().filter(|s| s.starts_with("guidance=")).count(),
        1
    );
    assert_eq!(field(&out, "tracking="), expected, "{out}");
    assert_eq!(field(&out, "activated="), "false");
    assert!(!p.0.join(".factory/guidance-qa-deadline.tsv").exists());
    out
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
        "{id}\t{}\t{}\t{}\t{n}\t{}\n",
        digest(&dir.join("attempt.txt")),
        digest(&usage),
        "a".repeat(64),
        field(&preview, "guidance_origin=")
    )
}

#[test]
fn revision_compares_independent_cases_and_never_activates_a_simulation() {
    let p = Project::new();
    let plan = prepare_revision(&p, "simulated", PROPOSED);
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
    track(&p, "inconclusive", 1);
    assert!(!improvement(&p).try_exists().unwrap());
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

fn winning_revision(p: &Project, proposed: &str) -> (String, String) {
    // Exercise the operator declaration with fresh synthetic records only.
    // The temporary PATH contains a counting client double, never a provider.
    prepare_revision(p, "live", proposed);
    let (mut before, mut after) = (String::new(), String::new());
    for i in 1..=2 {
        before += &trial(p, "qa-deadline", "current", i, "BAD");
        before += &trial(p, "qa-order", "current", i, &reply("ORDER"));
        after += &trial(p, "qa-deadline", "proposed", i, &reply("DEADLINE"));
        after += &trial(p, "qa-order", "proposed", i, &reply("ORDER"));
    }
    private(p, "before", &before);
    private(p, "after", &after);
    (before, after)
}

#[test]
fn tracking_preserves_the_first_gain_and_blocks_a_later_loss() {
    let history = Project::new();
    for (run, issue) in [(ID, 17), ("factory.Example124", 22)] {
        history.attempt(run, issue, None);
        history.note(run, INPUT);
    }
    let suggestion = history.improve();
    let p = Project::new();
    let (before, after) = winning_revision(&p, field(&suggestion, "proposed="));
    let path = improvement(&p);
    assert_eq!(field(&invoke(&p, &COMPARE, 0), "guidance="), "improved");
    assert!(!path.try_exists().unwrap());
    let recorded = track(&p, "recorded", 0);
    assert_eq!(
        field(&recorded, "proposed_sha256="),
        field(&suggestion, "proposed_sha256=")
    );
    assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    let saved = fs::read(&path).unwrap();
    track(&p, "unchanged", 0);
    assert_eq!(fs::read(&path).unwrap(), saved);
    let mut review = COMPARE;
    review[..2].copy_from_slice(&["guidance", "--plan"]);
    assert_eq!(field(&output(&p, &review, 0), "guidance="), "optional");

    let mut later = String::new();
    for i in 1..=2 {
        later += &trial(&p, "qa-deadline", "proposed", i, &reply("DEADLINE"));
        later += &trial(&p, "qa-order", "proposed", i, &reply("ORDER"));
    }
    private(&p, "after", &later);
    track(&p, "retained", 0);
    assert_eq!(field(&output(&p, &review, 0), "guidance="), "optional");
    let mixed = format!(
        "{}\n{}",
        after.lines().next().unwrap(),
        later.split_once('\n').unwrap().1
    );
    private(&p, "after", &mixed);
    let reused = track(&p, "inconclusive", 1);
    assert_eq!(field(&reused, "tracking_reason="), "reused_attempt");
    assert_eq!(invoke(&p, &review, 1), "guidance=unavailable\n");

    // One target pair still gains, but the other has lost a previous success.
    let loss = trial(&p, "qa-deadline", "proposed", 1, "BAD");
    private(
        &p,
        "after",
        &format!("{loss}{}", after.split_once('\n').unwrap().1),
    );
    let regression = track(&p, "regression", 1);
    assert_eq!(field(&regression, "guidance="), "improved");
    assert_eq!(invoke(&p, &review, 1), "guidance=unavailable\n");
    assert!(
        !p.0.join(".factory/guidance-qa-deadline.tsv")
            .try_exists()
            .unwrap()
    );
    assert_eq!(fs::read(&path).unwrap(), saved);

    for (name, data) in [("before", &before), ("after", &after)] {
        private(&p, name, &data.replace(&"a".repeat(64), &"b".repeat(64)));
    }
    let changed = track(&p, "inconclusive", 1);
    assert_eq!(field(&changed, "guidance="), "improved");
    assert_eq!(fs::read(&path).unwrap(), saved);

    private(&p, "before", &before);
    private(&p, "after", &after);
    let first = saved.iter().position(|b| *b == b'\n').unwrap();
    let mut changed = saved.clone();
    changed[first + 1] ^= 1;
    fs::write(&path, &changed).unwrap();
    let invalid = track(&p, "inconclusive", 1);
    assert_eq!(field(&invalid, "tracking_reason="), "invalid_baseline");
    fs::write(&path, "tampered\n").unwrap();
    track(&p, "inconclusive", 1);
    assert_eq!(fs::read(&path).unwrap(), b"tampered\n");
}

#[test]
fn guidance_preview_never_creates_a_journal_before_an_explicit_decision() {
    let p = Project::new();
    winning_revision(&p, PROPOSED);
    let mut args = COMPARE.to_vec();
    args[..2].copy_from_slice(&["guidance", "--plan"]);
    let journal = p.0.join(".factory/guidance-qa-deadline.tsv");
    let preview = output(&p, &args, 0);
    assert_eq!(field(&preview, "guidance="), "optional");
    assert!(!improvement(&p).try_exists().unwrap());
    assert_eq!(field(&preview, "origin="), "live_declared");
    assert_eq!(field(&preview, "reason="), "target_gain");
    assert_eq!(field(&preview, "current="), CURRENT);
    assert_eq!(field(&preview, "proposed="), PROPOSED);
    assert_eq!(field(&preview, "replaces="), "-");
    assert!(!journal.try_exists().unwrap());
    assert_eq!(output(&p, &args, 0), preview);
    let token = field(&preview, "review_sha256=");
    args.extend(["--automatic", token]);
    invoke(&p, &args, 2);
    assert!(!journal.try_exists().unwrap());
    args[7] = "--approve";
    let decision = invoke(&p, &args, 0);
    assert_eq!(field(&decision, "guidance="), "approve");
    let id = field(&decision, "approval_sha256=");
    let saved = fs::read(&journal).unwrap();
    let next = output(&p, &args[..7], 0);
    assert_eq!(field(&next, "replaces="), id);
    assert_ne!(field(&next, "review_sha256="), token);
    assert_eq!(invoke(&p, &args, 1), "guidance=unavailable\n");
    assert_eq!(fs::read(&journal).unwrap(), saved);
    assert_eq!(
        fs::read_to_string(p.0.join("claude.calls"))
            .unwrap()
            .lines()
            .count(),
        8
    );
    check_selected_use(&p, id, &journal);
}

fn check_selected_use(p: &Project, approval: &str, journal: &Path) {
    // The test PATH contains only the project fixtures, including git and gh.
    fs::create_dir_all(p.0.join("src/doctor")).unwrap();
    fs::create_dir(p.0.join("tests")).unwrap();
    for file in [
        "Cargo.lock",
        "README.md",
        "src/main.rs",
        "src/doctor/tools.rs",
    ] {
        private(p, file, "");
    }
    private(p, "issue", "team/tool\nmain\nabc\n13\nCheck the deadline\n");
    private(
        p,
        "team",
        &format!(
            "product p codex\narchitect a codex\nengineer e codex\nqa qa-01 claude | {CURRENT}\nreviewer r claude\n"
        ),
    );
    for (name, body) in [
        (
            "git",
            r#"case "$*" in
        "rev-parse HEAD") echo abc;;
        "remote get-url --all origin") echo https://github.com/team/tool.git;;
        "rev-parse --show-prefix"|"status --porcelain --untracked-files=no"|"ls-files --others -- src tests") ;;
        *) exit 1;;
        esac"#,
        ),
        ("gh", "/bin/cat issue"),
        (
            "codex",
            r#"read -r role
        /bin/cat >/dev/null
        case "$role" in
        "Role: Product Engineer") printf 'APPROVE\nCheck time';;
        "Role: Software Architect") printf 'APPROVE\nsrc/doctor/tools.rs';;
        *) exit 1;;
        esac"#,
        ),
    ] {
        let path = p.0.join(name);
        fs::write(&path, format!("#!/bin/sh\nset -eu\n{body}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let plan = "plan --project . --profile rust --team team --issue 13";
    let out = invoke(p, &plan.split_ascii_whitespace().collect::<Vec<_>>(), 0);
    let path = Path::new(field(&out, "Plano: "));
    let id = path
        .parent()
        .unwrap()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap();
    let hash = field(&out, "plan_sha256=");
    let request = format!(
        "preview qa --lang en --baseline full --max-calls 1 \
         --allow claude@Anthropic --limit claude@Anthropic --model qa=claude-sonnet-4-6 \
         --issue-file issue --guidance qa-deadline {approval} {PLAN} before after \
         -- --project . --team team --plan {id} --approve {hash}"
    );
    let mut args = request.split_ascii_whitespace().collect::<Vec<_>>();
    let preview = output(p, &args, 0);
    assert_eq!(field(&preview, "guidance_approval_sha256="), approval);
    assert_eq!(fs::read_to_string(journal).unwrap().lines().count(), 1);
    let key = field(&preview, "selection_sha256=");
    args.splice(..1, ["select", "--approve", key]);
    private(
        p,
        "claude.answer",
        r#"{"type":"result","subtype":"success","is_error":false,"result":"ACCEPTANCE\n#[test] fn deadline() {}","modelUsage":{"claude-sonnet-4-6":{"outputTokens":2}}}"#,
    );
    let done = output(p, &args, 0);
    let review = digest(&p.0.join(path.with_file_name("review.txt")));
    assert!(done.contains(&format!("review_sha256={review}")));
    let sent = fs::read_to_string(p.0.join("claude.input")).unwrap();
    assert_eq!(sent.matches(PROPOSED).count(), 1);
    for data in [
        CURRENT,
        approval,
        "PRIVATE_NOTE",
        "ORDER_NOTE",
        "assert.deepEqual",
    ] {
        assert!(!sent.contains(data));
    }
    let receipt = p.0.join(format!(".factory/selection-{key}.tsv"));
    let history = fs::read_to_string(journal).unwrap();
    assert_eq!(history.lines().count(), 2);
    assert!(history.contains(&format!("\tuse\t{approval}\t{key}\t{}\t", digest(&receipt))));
    output(p, &args, 1);
    assert_eq!(fs::read_to_string(journal).unwrap(), history);
    assert_eq!(
        fs::read_to_string(p.0.join("claude.calls"))
            .unwrap()
            .lines()
            .count(),
        9
    );
}
