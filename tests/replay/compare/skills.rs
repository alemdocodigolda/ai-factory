use super::*;

const MODEL: &str = "claude-sonnet-4-6";

fn options() -> Vec<&'static str> {
    let mut args = REVIEW.to_vec();
    args[8] = "claude";
    args.extend(["--model", MODEL, "--skill", "ponytail"]);
    args
}

fn trial(w: &Workspace, args: &[&str], answer: &str) -> String {
    let model = args[12];
    let reply = format!(
        r#"{{"type":"result","subtype":"success","result":"{answer}","is_error":false,"modelUsage":{{"{model}":{{"outputTokens":2}}}},"usage":{{"input_tokens":10,"output_tokens":2}}}}"#
    );
    fs::write(w.0.join("bin/claude.answer"), reply).unwrap();
    let preview = w.invoke_mode(args, 0, "structured");
    let id = field(&preview, "attempt");
    let approval = field(&preview, "approval_sha256");
    let confirm = approve(args, &id, &approval);
    w.invoke_mode(&confirm, i32::from(answer.is_empty()), "structured");
    id
}

fn comparison(skill: &str) -> Vec<&str> {
    let mut args = ARGS.to_vec();
    args.extend(["--skill", skill]);
    args
}

// Model one previous reviewed build by sealing its exact input, version and
// approval. Only this fixture writes historical evidence.
fn previous(w: &Workspace, id: &str, version: &str, body: &str) -> String {
    let dir = w.0.join("target/replays").join(id);
    let path = dir.join("skill.txt");
    let current = fs::read_to_string(&path).unwrap();
    let report = fs::read_to_string(dir.join("attempt.txt")).unwrap();
    let old = field(&report, "skill");
    let input = fs::read_to_string(w.0.join("bin/claude.input")).unwrap();
    let input = input
        .replace(
            "Skill ponytail (v1)",
            &format!("Skill ponytail ({version})"),
        )
        .replace(&current, body);
    let scratch = w.0.join("synthetic");
    fs::write(&scratch, input).unwrap();
    fs::write(&path, body).unwrap();
    let changed = report
        .replace(&old, &format!("ponytail {version} {}", digest(&path)))
        .replace(&field(&report, "input_sha256"), &digest(&scratch));
    fs::write(&scratch, changed.split_once("approval_sha256=").unwrap().0).unwrap();
    seal(
        w,
        id,
        changed.replace(&field(&report, "approval_sha256"), &digest(&scratch)),
    )
}

#[test]
fn only_a_declared_skill_change_can_explain_a_matched_regression() {
    let w = fixture();
    let args = options();
    let first = trial(&w, &args, "APPROVE");
    let input = fs::read_to_string(w.0.join("bin/claude.input")).unwrap();
    for skill in ["ponytail", "ub-mode"] {
        assert_eq!(input.matches(&format!("Skill {skill} (v1)")).count(), 1);
    }
    let left = previous(&w, &first, "v2", "Keep the change small.");
    manifest(&w, "a.tsv", &left);
    let second = trial(&w, &args, "REQUEST_CHANGES");
    manifest(&w, "b.tsv", &entry(&w, &second));
    let out = w.invoke(&comparison("ponytail"), 0);
    for marker in [
        "origin=simulated_declared",
        "skill=ponytail",
        "left_version=v2",
        "right_version=v1",
        "pairs=1",
        "change=regression",
        "regressions=1",
        "cost=unavailable(0/1)",
        "human_acceptance=not_assessed",
    ] {
        assert!(out.contains(marker), "missing {marker}: {out}");
    }
    assert_eq!(out.matches("model=claude-sonnet-4-6").count(), 2);
    assert!(!out.contains("Keep the change"));
    for (name, id, amount) in [("a.tsv", &first, "0.15"), ("b.tsv", &second, "0.01")] {
        let path =
            w.0.join("target/replays")
                .join(id)
                .join(format!("usage-{id}.tsv"));
        let usage = fs::read_to_string(&path).unwrap();
        fs::write(
            path,
            usage.replace("\t-\t-\n", &format!("\t{amount}\tEUR\n")),
        )
        .unwrap();
        manifest(&w, name, &entry(&w, id));
    }
    let cheaper = w.invoke(&comparison("ponytail"), 0);
    assert!(cheaper.contains("change=regression") && cheaper.contains("gains=0"));
    assert!(
        cheaper.contains("cost=0.01 EUR(1/1) cost_per_verified_success=unavailable"),
        "{cheaper}"
    );
    for command in [&ARGS[..], &comparison("ub-mode")] {
        assert!(w.invoke(command, 1).contains("comparison=inconclusive"));
    }
    assert_eq!(
        fs::read_to_string(w.0.join("bin/claude.calls")).unwrap(),
        "called\ncalled\n"
    );
}

fn inconclusive(w: &Workspace) {
    let output = w.invoke(&comparison("ponytail"), 1);
    assert!(output.contains("comparison=inconclusive"), "{output}");
    assert!(!output.contains("pairs="));
}

#[test]
fn the_approved_copy_and_model_are_required_before_one_call() {
    let w = fixture();
    let mut args = options();
    for invalid in ["pstack/architect", "foreign", "../PRIVATE"] {
        args[14] = invalid;
        w.invoke_mode(&args, 2, "structured");
    }
    args[2] = "agents-count";
    args[6] = "engineer";
    args[14] = "pstack/poteto-mode";
    assert!(
        w.invoke_mode(&args, 0, "structured")
            .contains("skill=pstack/poteto-mode v1 ")
    );
    args = options();
    args.drain(11..13);
    w.invoke_mode(&args, 2, "structured");
    args = options();
    let preview = w.invoke_mode(&args, 0, "structured");
    let id = field(&preview, "attempt");
    let dir = w.0.join("target/replays").join(&id);
    let path = dir.join("skill.txt");
    let expected = fs::read_to_string(&path).unwrap();
    assert_eq!(
        field(&preview, "skill"),
        format!("ponytail v1 {}", digest(&path))
    );
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(!preview.contains(&expected));
    let hash = field(&preview, "approval_sha256");
    let mut confirm = approve(&args, &id, &hash);
    confirm[14] = "ub-mode";
    w.invoke_mode(&confirm, 1, "structured");
    confirm[14] = "ponytail";
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    w.invoke_mode(&confirm, 1, "structured");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&path, "edited").unwrap();
    w.invoke_mode(&confirm, 1, "structured");
    fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink(dir.join("preview.txt"), &path).unwrap();
    w.invoke_mode(&confirm, 1, "structured");
    assert!(!dir.join("attempt.txt").exists());
    assert!(!w.0.join("bin/claude.calls").exists());
}

#[test]
fn stale_missing_unchanged_or_unmatched_skill_proofs_do_not_score() {
    let w = fixture();
    let mut args = options();
    let id = trial(&w, &args, "APPROVE");
    let initial = entry(&w, &id);
    let other = trial(&w, &args, "APPROVE");
    let right = entry(&w, &other);
    manifest(&w, "a.tsv", &initial);
    manifest(&w, "b.tsv", &right);
    inconclusive(&w);
    let dir = w.0.join("target/replays").join(&id);
    let path = dir.join("skill.txt");
    let original = fs::read_to_string(&path).unwrap();
    let old = previous(&w, &id, "v2", &original);
    inconclusive(&w); // unchanged manifest after a report changed
    manifest(&w, "a.tsv", &old);
    assert!(
        w.invoke(&comparison("ponytail"), 0)
            .contains("left_version=v2")
    );
    let revised = previous(&w, &id, "v1", "Check public behaviour.");
    manifest(&w, "a.tsv", &revised);
    let out = w.invoke(&comparison("ponytail"), 0);
    assert!(out.contains("left_version=v1") && out.contains("right_version=v1"));
    for row in [
        right.replace("\t1\t", "\t2\t"),
        right.replace("simulated", "live"),
        right.replace(&"a".repeat(64), &"b".repeat(64)),
        initial.clone(),
        String::new(),
    ] {
        manifest(&w, "b.tsv", &row);
        inconclusive(&w);
    }
    args[12] = "claude-opus-4-6";
    let changed = trial(&w, &args, "APPROVE");
    manifest(&w, "b.tsv", &entry(&w, &changed));
    inconclusive(&w);
    let legacy = model_trial(&w, "review-a", MODEL, MODEL, 0);
    manifest(&w, "b.tsv", &legacy);
    inconclusive(&w);
    manifest(&w, "b.tsv", &right);
    fs::write(&path, "Check only a different case.").unwrap();
    inconclusive(&w);
    fs::remove_file(&path).unwrap();
    inconclusive(&w);
}

#[test]
fn skills_leave_qa_test_consent_independent() {
    let w = fixture();
    let mut args = options();
    args[2] = "qa-order";
    args[6] = "qa";
    args[14] = "pstack/tdd";
    let reply = r"ACCEPTANCE\nassert.equal(1,1);";
    let id = trial(&w, &args, reply);
    let dir = w.0.join("target/replays").join(&id);
    assert!(!dir.join("qa.test").exists());
    let input = fs::read_to_string(w.0.join("bin/claude.input")).unwrap();
    for rule in [
        "Skill pstack/tdd",
        "Skill ub-mode",
        "concrete input",
        "observable failing test",
    ] {
        assert_eq!(input.matches(rule).count(), 1);
    }
    assert!(
        w.invoke(&["evaluate", "outcome", "--attempt", &id], 0)
            .contains("reason=review_required")
    );
    w.invoke(
        &["trial", "verify", "--attempt", &id, "--assertion", "1"],
        1,
    );
    let mut guided = args.clone();
    guided.extend(["--guidance", "private", "current"]);
    w.invoke_mode(&guided, 2, "structured");
    args.push("--keep-test");
    let retained = trial(&w, &args, reply);
    let dir = w.0.join("target/replays").join(&retained);
    assert_eq!(
        fs::read_to_string(dir.join("qa.test")).unwrap(),
        "assert.equal(1,1);"
    );
    let review = w.invoke(
        &[
            "trial",
            "verify",
            "--attempt",
            &retained,
            "--assertion",
            "1",
        ],
        0,
    );
    let report = fs::read_to_string(dir.join("attempt.txt")).unwrap();
    assert_ne!(
        field(&review, "approval_sha256"),
        field(&report, "approval_sha256")
    );
    assert_eq!(
        fs::read_to_string(w.0.join("bin/claude.calls")).unwrap(),
        "called\ncalled\n"
    );
}

#[test]
fn empty_result_stops_after_one_call_and_no_decision() {
    let w = fixture();
    let id = trial(&w, &options(), "");
    let dir = w.0.join("target/replays").join(&id);
    let report = fs::read_to_string(dir.join("attempt.txt")).unwrap();
    let rows = fs::read_to_string(dir.join("stages-v1.tsv")).unwrap();
    assert!(report.ends_with("state=failed\n") && !report.contains("review="));
    assert_eq!(rows.matches("begin\tworker\treviewer\tclaude").count(), 1);
    assert!(rows.contains("end\tfailed\t"));
    assert!(rows.ends_with("stop\tinvalid_response\n"), "{rows}");
    assert_eq!(
        fs::read_to_string(w.0.join("bin/claude.calls")).unwrap(),
        "called\n"
    );
}

#[test]
fn another_instruction_or_missing_model_proof_blocks_the_pair() {
    let w = fixture();
    let args = options();
    let id = trial(&w, &args, "APPROVE");
    let other = trial(&w, &args, "APPROVE");
    let right = entry(&w, &other);
    manifest(&w, "b.tsv", &right);
    let input = w.0.join("bin/claude.input");
    let original = fs::read_to_string(&input).unwrap();
    fs::write(
        &input,
        original.replace("Validate inputs once", "Validate twice"),
    )
    .unwrap();
    let stale = previous(&w, &id, "v2", "Keep scope small.");
    manifest(&w, "a.tsv", &stale);
    inconclusive(&w);
    let dir = w.0.join("target/replays").join(&id);
    let body = fs::read_to_string(dir.join("skill.txt")).unwrap();
    let current =
        fs::read_to_string(w.0.join("target/replays").join(&other).join("skill.txt")).unwrap();
    fs::write(&input, original.replace(&current, &body)).unwrap();
    let old = previous(&w, &id, "v2", &body);
    manifest(&w, "a.tsv", &old);
    assert!(w.invoke(&comparison("ponytail"), 0).contains("pairs=1"));
    let usage = dir.join(format!("usage-{id}.tsv"));
    let raw = fs::read_to_string(&usage).unwrap();
    fs::write(&usage, raw.replace(MODEL, "-")).unwrap();
    manifest(&w, "a.tsv", &entry(&w, &id));
    inconclusive(&w);
    fs::remove_file(usage).unwrap();
    manifest(
        &w,
        "a.tsv",
        &old.replace(old.split('\t').nth(2).unwrap(), "-"),
    );
    inconclusive(&w);
}

#[test]
fn no_partial_result_or_substitution_can_stand_for_one_skill_change() {
    let w = fixture();
    let mut args = options();
    let first = trial(&w, &args, "APPROVE");
    let left = previous(&w, &first, "v2", "Keep scope small.");
    manifest(&w, "a.tsv", &left);
    let current = trial(&w, &args, "APPROVE");
    let right = entry(&w, &current);
    let extra = trial(&w, &args, "APPROVE");
    let repeat = entry(&w, &extra).replace("\t1\t", "\t2\t");
    manifest(&w, "b.tsv", &format!("{right}{repeat}"));
    inconclusive(&w);
    manifest(&w, "a.tsv", &format!("{left}{repeat}"));
    manifest(&w, "b.tsv", &right);
    inconclusive(&w);
    args[14] = "ub-mode";
    let replacement = trial(&w, &args, "APPROVE");
    let row = entry(&w, &replacement);
    manifest(&w, "a.tsv", &left);
    manifest(&w, "b.tsv", &row);
    inconclusive(&w);
    manifest(&w, "a.tsv", &row);
    manifest(&w, "b.tsv", &right);
    inconclusive(&w);
}

#[path = "reflect.rs"]
mod reflect;
