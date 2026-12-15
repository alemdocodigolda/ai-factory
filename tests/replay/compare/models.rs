use super::*;

const SONNET: &str = "claude-sonnet-4-6";
const OPUS: &str = "claude-opus-4-6";
const COMMAND: [&str; 18] = [
    "recommend",
    "model",
    "run",
    "reviewer",
    "rust",
    "agents-count",
    "--allow",
    "claude@Anthropic",
    "--limit",
    "claude@Anthropic",
    "--preset",
    "default",
    "--left",
    "a.tsv",
    "--right",
    "b.tsv",
    "--prefer",
    "cost",
];

fn sample(w: &Workspace, model: &str, price: &str, elapsed: u64) -> String {
    let mut result = String::new();
    for case in ["review-a", "review-b"] {
        for repeat in 1..=2 {
            let item = model_trial(w, case, model, model, 0);
            let id = item.split('\t').next().unwrap();
            let dir = w.0.join("target/replays").join(id);
            let usage = dir.join(format!("usage-{id}.tsv"));
            let row = fs::read_to_string(&usage).unwrap();
            fs::write(
                &usage,
                format!("{}\t{price}\n", row.strip_suffix("\t-\t-\n").unwrap()),
            )
            .unwrap();
            let stages = dir.join("stages-v1.tsv");
            let trace = fs::read_to_string(&stages).unwrap();
            let start = trace.split_once("end\tok\t").unwrap().0;
            fs::write(&stages, format!("{start}end\tok\t{elapsed}\n")).unwrap();
            let report = fs::read_to_string(dir.join("attempt.txt")).unwrap();
            let mut changed = report.replace(&field(&report, "stages_sha256"), &digest(&stages));
            if case == "review-b" {
                changed = changed.replace("review=approved", "review=not_approved");
            }
            result.push_str(
                &seal(w, id, changed)
                    .replace("\t1\tsimulated\n", &format!("\t{repeat}\tsimulated\n")),
            );
        }
    }
    result
}

fn prepare() -> Workspace {
    let w = fixture();
    manifest(&w, "a.tsv", &sample(&w, SONNET, "0.01\tEUR", 30));
    manifest(&w, "b.tsv", &sample(&w, OPUS, "0.02\tEUR", 10));
    w
}

#[test]
fn model_selection_has_no_real_winner_for_simulated_price_and_duration() {
    let w = prepare();
    let mut args = COMMAND;
    let cost = w.invoke_mode(&args, 1, "structured");
    assert!(cost.contains("hypothetical=claude-sonnet-4-6"), "{cost}");
    assert!(cost.contains("selection=manual\nreason=simulated_only"));
    assert!(cost.contains("origin=simulated_declared"));
    manifest(
        &w,
        "selection.txt",
        cost.split_once("evidence_sha256=").unwrap().0,
    );
    assert_eq!(
        field(&cost, "evidence_sha256"),
        digest(&w.0.join("selection.txt"))
    );
    assert_eq!(cost.matches("verified=4/4").count(), 2);
    assert!(cost.contains("cost_per_verified_success=0.01 EUR"));
    assert!(cost.contains("median_ms=10(4/4)"));
    assert_eq!(cost, w.invoke_mode(&args, 1, "structured"));
    args[17] = "duration";
    let duration = w.invoke_mode(&args, 1, "structured");
    assert!(duration.contains("hypothetical=claude-opus-4-6"));
    assert_ne!(
        field(&cost, "evidence_sha256"),
        field(&duration, "evidence_sha256")
    );
    assert_eq!(
        fs::read_to_string(w.0.join("bin/claude.calls")).unwrap(),
        "called\n".repeat(8)
    );
}

fn run(w: &Workspace, args: &[&str]) -> String {
    let output = w.invoke_mode(args, 1, "structured");
    assert!(output.contains("selection=manual"), "{output}");
    output
}

fn read(w: &Workspace, name: &str) -> String {
    fs::read_to_string(w.0.join(name)).unwrap()
}

fn change(w: &Workspace, name: &str, before: &str, after: &str) {
    let text = read(w, name);
    let line = text.lines().next().unwrap();
    let id = line.split('\t').next().unwrap();
    let report = read(w, &format!("target/replays/{id}/attempt.txt"));
    assert!(report.contains(before), "missing {before}");
    let altered = seal(w, id, report.replace(before, after));
    manifest(w, name, &text.replacen(&format!("{line}\n"), &altered, 1));
}

#[test]
fn model_selection_refuses_lower_prices_when_quality_or_process_fails() {
    let w = prepare();
    let mut args = COMMAND.to_vec();
    args[17] = "manual";
    assert!(run(&w, &args).contains("reason=manual_required"));
    args.extend(["--model", OPUS]);
    let manual = run(&w, &args);
    assert!(
        manual.contains("rule=operator_choice") && manual.contains(&format!("hypothetical={OPUS}"))
    );
    let left = read(&w, "a.tsv");
    let reversed = left
        .lines()
        .cycle()
        .skip(2)
        .take(4)
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    manifest(&w, "a.tsv", &reversed);
    change(&w, "a.tsv", "review=not_approved", "review=approved");
    let result = run(&w, &COMMAND);
    for marker in [
        "verified=3/4",
        "left_excluded=missed_defect",
        "rule=mandatory_checks",
        "hypothetical=claude-opus-4-6",
        "cost=0.04 EUR(4/4)",
    ] {
        assert!(result.contains(marker), "{marker} missing from {result}");
    }
    args[19] = SONNET;
    assert!(run(&w, &args).contains("reason=manual_excluded"));
    change(&w, "b.tsv", "dispatch=reviewer", "dispatch=qa");
    let rejected = run(&w, &COMMAND);
    assert!(rejected.contains("right_excluded=mandatory_process"));
    assert!(rejected.contains("reason=no_qualified_model") && !rejected.contains("hypothetical="));
    change(&w, "a.tsv", "review=approved", "review=not_approved");
    assert!(run(&w, &COMMAND).contains(&format!("hypothetical={SONNET}")));
}

#[test]
fn model_selection_requires_repeated_recent_pairs_and_current_evidence() {
    let w = prepare();
    let (a, b) = (read(&w, "a.tsv"), read(&w, "b.tsv"));
    let first = |s: &str| s.lines().take(2).collect::<Vec<_>>().join("\n") + "\n";
    manifest(&w, "a.tsv", &first(&a));
    manifest(&w, "b.tsv", &first(&b));
    assert!(run(&w, &COMMAND).contains("reason=insufficient_trials"));
    manifest(&w, "b.tsv", &b);
    assert!(run(&w, &COMMAND).contains("reason=unmatched"));
    manifest(&w, "a.tsv", &a);
    let id = a.split('\t').next().unwrap();
    let original = read(&w, &format!("target/replays/{id}/attempt.txt"));
    let started = field(&original, "started_unix");
    change(
        &w,
        "a.tsv",
        &format!("started_unix={started}"),
        "started_unix=1",
    );
    assert!(run(&w, &COMMAND).contains("reason=stale_trials"));
    change(&w, "a.tsv", "started_unix=1\n", "");
    assert!(run(&w, &COMMAND).contains("reason=invalid_date"));
    manifest(&w, "a.tsv", &a);
    assert!(run(&w, &COMMAND).contains("reason=stale_evidence"));
    fs::write(
        w.0.join(format!("target/replays/{id}/attempt.txt")),
        original,
    )
    .unwrap();
    assert!(w.invoke(&COMMAND, 1).contains("reason=unsupported_mode"));
    client(&w, "claude", "exit 99");
    assert!(run(&w, &COMMAND).contains("reason=changed_worker"));
}

#[test]
fn model_selection_keeps_scope_restrictions_and_configuration() {
    let w = fixture();
    for (index, value, reason) in [
        (2, "qa", "unevaluated_role"),
        (3, "qa", "role_not_on_team"),
        (4, "node", "wrong_profile"),
        (5, "qa-deadline", "wrong_workload"),
        (5, "unknown", "unknown_workload"),
        (7, "none", "excluído pelo operador"),
        (9, "local", "exigido processamento local"),
        (9, "none", "excluído pelo projeto"),
        (13, "missing.tsv", "manifest"),
    ] {
        let mut args = COMMAND;
        args[index] = value;
        let output = run(&w, &args);
        assert!(output.contains(reason), "{output}");
    }
    let mut args = COMMAND;
    args[3] = "qa";
    args[11] = "full";
    args[5] = "qa-deadline";
    assert!(run(&w, &args).contains("reason=unevaluated_role"));
    args[2] = "qa";
    args[7] = "codex@OpenAI";
    args[9] = "codex@OpenAI";
    assert!(run(&w, &args).contains("reason=manifest"));
    let mut args = COMMAND;
    args[10] = "--team";
    args[11] = "roles.team";
    for worker in ["different claude", "reviewer-01 claude | PRIVATE_MARKER"] {
        fs::write(
            w.0.join("roles.team"),
            format!("engineer dev codex\nreviewer {worker}\n"),
        )
        .unwrap();
        assert!(run(&w, &args).contains("reason=changed_worker"));
    }
    for i in [6, 8, 10, 12, 14, 16, 17] {
        let mut bad = COMMAND;
        bad[i] = "invalid";
        w.invoke_mode(&bad, 2, "structured");
    }
    w.invoke(&COMMAND[..6], 2);
    w.invoke(&COMMAND[..2], 2);
    let mut mixed = COMMAND.to_vec();
    mixed.extend(["--model", OPUS]);
    w.invoke(&mixed, 2);
    let (control, _) = w.replay("security-required", 0);
    manifest(&w, "a.tsv", &entry(&w, &field(&control, "attempt")));
    assert!(run(&w, &COMMAND).contains("reason=wrong_role"));
    assert!(!w.0.join("bin/claude.calls").exists());
}

#[test]
fn model_selection_is_manual_on_ties_missing_costs_and_mixed_currencies() {
    let w = fixture();
    let a = sample(&w, SONNET, "0.01\tEUR", 4);
    let b = sample(&w, OPUS, "0.01\tEUR", 4);
    manifest(&w, "a.tsv", &a);
    manifest(&w, "b.tsv", &b);
    assert!(run(&w, &COMMAND).contains("reason=tie"));
    let id = a.split('\t').next().unwrap();
    let usage =
        w.0.join("target/replays")
            .join(id)
            .join(format!("usage-{id}.tsv"));
    let text = fs::read_to_string(&usage).unwrap();
    fs::write(&usage, text.replace("0.01\tEUR", "-\t-")).unwrap();
    let rest = a.split_once('\n').unwrap().1;
    manifest(&w, "a.tsv", &format!("{}{rest}", entry(&w, id)));
    let out = run(&w, &COMMAND);
    assert!(
        out.contains("reason=incomplete_cost")
            && out.contains("cost_per_verified_success=unavailable")
    );
    let mut args = COMMAND;
    args[17] = "duration";
    assert!(run(&w, &args).contains("reason=tie"));
    let mut dollars = String::new();
    for line in a.lines() {
        let id = line.split('\t').next().unwrap();
        let path =
            w.0.join("target/replays")
                .join(id)
                .join(format!("usage-{id}.tsv"));
        let row = fs::read_to_string(&path).unwrap();
        let body = row.split_once('\n').unwrap().0;
        let counts = text.split_once('\n').unwrap().1.replace("EUR", "USD");
        fs::write(&path, format!("{body}\n{counts}")).unwrap();
        let repeat = line.split('\t').nth(4).unwrap();
        dollars
            .push_str(&entry(&w, id).replace("\t1\tsimulated", &format!("\t{repeat}\tsimulated")));
    }
    manifest(&w, "a.tsv", &dollars);
    assert!(run(&w, &COMMAND).contains("reason=incompatible_currencies"));
    let mut wrong = COMMAND;
    wrong[4] = "node";
    wrong[5] = "count-names";
    assert!(run(&w, &wrong).contains("reason=wrong_workload"));
}

#[test]
fn model_selection_counts_a_failed_confirmation_and_never_uses_an_alias() {
    let w = fixture();
    let a = sample(&w, SONNET, "0.01\tEUR", 30);
    let b = sample(&w, OPUS, "0.02\tEUR", 10);
    let failed = model_trial(&w, "review-a", SONNET, OPUS, 1);
    manifest(
        &w,
        "a.tsv",
        &format!("{failed}{}", a.split_once('\n').unwrap().1),
    );
    manifest(&w, "b.tsv", &b);
    let out = run(&w, &COMMAND);
    for key in [
        "reason=unverified_model",
        "failed=1/4",
        "verified=3/4",
        "left_excluded=failed_trial",
    ] {
        assert!(out.contains(key), "{key} missing from {out}");
    }
    assert!(!out.contains("hypothetical="));
}

#[test]
fn preview_keeps_simulated_model_evidence_out_of_executable_choices() {
    let w = prepare();
    fs::create_dir(w.0.join("src")).unwrap();
    fs::create_dir(w.0.join("tests")).unwrap();
    fs::write(w.0.join("src/lib.rs"), "pub fn run() {}").unwrap();
    fs::write(w.0.join("Cargo.lock"), "").unwrap();
    fs::write(w.0.join("case.rs"), "PRIVATE_MARKER").unwrap();
    let command = "preview run --lang en --baseline full --max-calls 2 --allow codex@OpenAI,claude@Anthropic --limit codex@OpenAI,claude@Anthropic --defaults --recommend reviewer agents-count --left a.tsv --right b.tsv --prefer cost -- --project . --preset default --accept case.rs --file src/lib.rs Goal";
    let args: Vec<_> = command.split_ascii_whitespace().collect();
    let result = w.invoke_mode(&args, 1, "structured");
    for expected in [
        "historical",
        "hypothetical=claude-sonnet-4-6",
        "reason=simulated_only",
        "model=unresolved",
        "status=incomplete",
    ] {
        assert!(result.contains(expected), "{result}");
    }
    assert!(!result.contains("selection_sha256="));
    assert_eq!(read(&w, "bin/claude.calls"), "called\n".repeat(8));
}
