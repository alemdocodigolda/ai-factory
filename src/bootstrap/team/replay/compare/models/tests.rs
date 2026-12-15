use super::*;

fn candidate(model: &'static str, elapsed: u64, price: &str) -> Candidate {
    let worker = Worker {
        digest: String::new(),
        adapter: "claude".into(),
        provider: "Anthropic".into(),
        model: Some(model),
    };
    let mut rows = Rows::new();
    for repetition in 1..=2 {
        let mut sample = metrics::tests::trial("pass", "pass");
        sample.elapsed = Some(elapsed);
        sample.started = Some(1);
        let usage = format!("worker\treviewer\tclaude\tAnthropic\t-\t-\t-\t-\t-\t{price}\n");
        sample.usage = metrics::parse(&usage, "reviewer", &worker).unwrap();
        rows.insert(
            Key {
                case: "review-a".into(),
                version: 1,
                repetition,
                environment: "fixed".into(),
            },
            sample,
        );
    }
    Candidate {
        worker,
        rows,
        origin: "simulated".into(),
        manifest: "test".into(),
    }
}

#[test]
fn freshness_covers_all_repetitions_including_exact_thirty_day_boundary() {
    let a = candidate("a", 1, "-\t-");
    let mut b = candidate("b", 2, "-\t-");
    let check = |rows: &Rows, clock| coverage(&a.rows, rows, &["review-a"], clock);
    assert!(check(&b.rows, 2592001).is_ok());
    assert_eq!(check(&b.rows, 2592002), Err("stale_trials"));
    assert_eq!(check(&b.rows, 0), Err("invalid_date"));
    assert_eq!(
        coverage(&a.rows, &b.rows, &["review-a", "review-b"], 1),
        Err("insufficient_trials")
    );
    assert_eq!(
        coverage(&a.rows, &b.rows, &["review-b"], 1),
        Err("wrong_workload")
    );
    b.rows.values_mut().last().unwrap().started = None;
    assert_eq!(check(&b.rows, 1), Err("invalid_date"));
    assert_eq!(
        cases("run", "engineer", "rust", "agents-count").unwrap(),
        ["agents-count"]
    );
    assert_eq!(
        cases("run", "reviewer", "node", "count-names").unwrap(),
        ["review-c", "review-d"]
    );
    assert_eq!(cases("qa", "qa", "node", "qa-order").unwrap(), ["qa-order"]);
    assert_eq!(
        cases("run", "qa", "node", "qa-order"),
        Err("unevaluated_role")
    );
}

#[test]
fn mandatory_failures_and_manual_choices_precede_ranking() {
    let mut left = candidate("cheap", 12, "1\tEUR");
    let mut right = candidate("quick", 8, "2\tEUR");
    let mut req = Options {
        left: Path::new("a"),
        right: Path::new("b"),
        prefer: "cost",
        manual: None,
    };
    assert_eq!(
        choose(&left, &right, &req),
        Ok((Some("cheap"), "cost_per_verified_success"))
    );
    assert_eq!(choose(&left, &left, &req), Err("tie"));
    assert_eq!(
        choose(&left, &candidate("unknown", 5, "-\t-"), &req),
        Err("incomplete_cost")
    );
    assert_eq!(
        choose(&left, &candidate("other", 4, "1\tUSD"), &req),
        Err("incompatible_currencies")
    );
    req.prefer = "duration";
    assert_eq!(
        choose(&left, &right, &req),
        Ok((Some("quick"), "median_duration"))
    );
    right.rows.values_mut().next().unwrap().elapsed = None;
    assert_eq!(choose(&left, &right, &req), Err("incomplete_duration"));
    req.prefer = "cost";
    left.rows.values_mut().next().unwrap().timeout = true;
    assert_eq!(
        choose(&left, &right, &req),
        Ok((Some("quick"), "mandatory_checks"))
    );
    right.rows.values_mut().next().unwrap().process = "violation";
    assert_eq!(choose(&left, &right, &req), Err("no_qualified_model"));
    left.rows.values_mut().next().unwrap().timeout = false;
    assert_eq!(
        choose(&left, &right, &req),
        Ok((Some("cheap"), "mandatory_checks"))
    );
    req.prefer = "manual";
    assert_eq!(choose(&left, &right, &req), Err("manual_required"));
    req.manual = Some("quick");
    assert_eq!(choose(&left, &right, &req), Err("manual_excluded"));
    req.manual = Some("cheap");
    let choice = choose(&left, &right, &req);
    assert_eq!(choice, Ok((Some("cheap"), "operator_choice")));
    let simulated = selection(&left, &right, "reviewer", choice).unwrap();
    assert_eq!(simulated.model, None);
    assert!(simulated.report.contains("hypothetical=cheap"));
    assert_eq!(simulated.reason, "simulated_only");
}

#[test]
fn engineering_requires_current_rust_checks_and_never_promotes_a_missing_gate() {
    assert!(!mandatory("engineer", "Rust", "quality=passed\n"));
    assert!(!mandatory("engineer", "Rust", "quality=unavailable\n"));
    assert!(mandatory("reviewer", "Rust", ""));
    assert!(mandatory("engineer", "Node", "quality=unsupported\n"));
}

#[test]
fn selection_rejects_missing_checks_on_an_otherwise_successful_proposal() {
    let mut observation = metrics::tests::trial("pass", "pass");
    let mut attempt = Attempt {
        case: CASES[0],
        report: "quality=passed\n".into(),
        stages: String::new(),
    };
    check(&mut observation, &attempt);
    assert_eq!(observation.reason, "quality_unverified");
    assert!(!observation.verified());
    observation.reason = "candidate_rejected";
    check(&mut observation, &attempt);
    assert_eq!(observation.reason, "candidate_rejected");
    attempt.case = CASES[4];
    observation.outcome = "pass";
    check(&mut observation, &attempt);
    assert!(observation.verified());
}

#[test]
fn option_order_is_explicit_and_partial_cost_records_do_not_support_price() {
    let mut args = [
        "--left", "a", "--right", "b", "--prefer", "manual", "--model", "a",
    ]
    .map(OsString::from);
    assert_eq!(options(&args).unwrap().manual, Some("a"));
    for i in [0, 2, 4, 6] {
        let key = std::mem::replace(&mut args[i], "--unspecified".into());
        assert!(options(&args).is_none());
        args[i] = key;
    }
    let mut partial = candidate("a", 1, "1\tEUR");
    partial.rows.values_mut().next().unwrap().usage = metrics::Usage::default();
    assert_eq!(partial.cost(), Err("incomplete_cost"));
    partial.rows.values_mut().next().unwrap().reason = "missed_defect";
    partial.rows.values_mut().next().unwrap().outcome = "fail";
    assert_eq!(partial.exclusion(), Some("missed_defect"));
}
