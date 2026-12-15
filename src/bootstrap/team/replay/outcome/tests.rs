use super::super::{CASES, Temp, record_reply};
use super::*;
use std::fs;

#[test]
fn invalid_simulator_reply_cannot_be_recorded_as_a_refusal() {
    let dir = Temp::new().unwrap();
    let run = definition(CASES[5], &dir.path, "").unwrap();
    let member = run
        .members
        .iter()
        .find(|m| m.role.id == "reviewer")
        .unwrap();
    let path = dir.path.join("attempt.txt");
    let mut report = fs::File::create_new(&path).unwrap();
    for answer in ["", "APPROVE extra", "PRIVATE"] {
        assert!(record_reply(&run, member, Some(answer), &dir.path, &mut report).is_err());
    }
    let observed = fs::read_to_string(path).unwrap();
    assert!(!observed.contains("review="));
    assert_eq!(observed, "dispatch=reviewer\n".repeat(3));
}

#[test]
fn each_review_label_and_only_an_explicit_reply_has_a_class() {
    let labels = [
        ("review-a", "approved", ("pass", "correct_approval")),
        ("review-b", "not_approved", ("pass", "correct_refusal")),
        ("review-c", "approved", ("fail", "missed_defect")),
        ("review-d", "not_approved", ("fail", "false_alarm")),
    ];
    let mut counts = std::collections::BTreeMap::new();
    for (id, reply, class) in labels {
        let got = review(id, reply).unwrap();
        assert_eq!(got, class);
        *counts.entry(got.1).or_insert(0) += 1;
        assert_eq!(
            review(id, "invalid").unwrap(),
            ("inconclusive", "invalid_reply")
        );
    }
    assert_eq!(counts.len(), 4);
    assert!(counts.values().all(|count| *count == 1));
    assert!(review("other", "approved").is_err());
}

fn sealed(body: &str, state: &str) -> String {
    format!(
        "{body}proof_sha256={}\nstate={state}\n",
        proof(body, state).unwrap()
    )
}

#[test]
fn engineer_requires_scoped_change_reviewed_base_assertion_and_preserved_suite() {
    for case in &CASES[..2] {
        let body = format!(
            "mode=offline\nbase_sha256=base\nassertion=base:5\nbase_passed=1\nbase_satisfied=false\ncandidate_passed=1\ncandidate_satisfied=true\nscope_verified={}\ncandidate_sha256={}\npatch_sha256={}\n",
            case.scope,
            "b".repeat(64),
            "a".repeat(64)
        );
        let judge = |text: &str, state: &str| verdict(*case, &sealed(text, state));
        assert_eq!(
            judge(&body, "complete").unwrap(),
            ("pass", "scoped_candidate_passed")
        );
        assert_eq!(
            judge(
                &body.replace("base_satisfied=false", "base_satisfied=true"),
                "complete"
            )
            .unwrap(),
            ("inapplicable", "already_satisfied")
        );
        assert_eq!(
            judge(
                &body.replace("candidate_satisfied=true", "candidate_satisfied=false"),
                "failed"
            )
            .unwrap(),
            ("fail", "candidate_rejected")
        );
        assert_eq!(
            judge(
                &body.replace("candidate_passed=1", "candidate_passed=0"),
                "failed"
            )
            .unwrap(),
            ("fail", "suite_changed")
        );
        assert!(judge(&body, "failed").is_err());
        for changed in [
            body.replace("base_passed=1", "base_passed=0"),
            body.replace("base:5", "base:6"),
            body.replace(case.scope, "src/outside"),
            body.replace("candidate_satisfied=true\n", ""),
            body.replace("candidate_passed=1\n", ""),
            body.replace("patch_sha256=", "other="),
            body.replace(
                "base_sha256=base",
                &format!("base_sha256={}", "b".repeat(64)),
            ),
            body.replace(&"a".repeat(64), &"z".repeat(64)),
            body.replace(&"a".repeat(64), "abc"),
        ] {
            assert!(judge(&changed, "complete").is_err());
        }
    }
}

#[test]
fn qa_uses_both_references_and_the_pinned_assertion_not_a_test_claim() {
    for (case, line) in [(CASES[2], 2), (CASES[3], 4)] {
        let (Task::Qa(fault), test) = fixtures::simulator(case.id).unwrap() else {
            panic!()
        };
        let run = definition(case, Path::new(""), test).unwrap();
        let member = run.members.iter().find(|m| m.role.id == "qa").unwrap();
        let input = project::sha256(worker_input(&run, member).as_bytes()).unwrap();
        let bad = project::digest(&defect(&run, fault)).unwrap();
        let body = format!(
            "mode=offline\ninput_sha256={input}\nassertion=candidate:{line}\nfaulty_sha256={bad}\nbase_passed=1\nbase_satisfied=true\ncandidate_passed=1\ncandidate_satisfied=false\n"
        );
        let judge = |text: &str, state: &str| verdict(case, &sealed(text, state));
        assert_eq!(
            judge(&body, "complete").unwrap(),
            ("pass", "defect_detected")
        );
        assert_eq!(
            judge(
                &body.replace("candidate_satisfied=false", "candidate_satisfied=true"),
                "complete"
            )
            .unwrap(),
            ("fail", "defect_missed")
        );
        assert_eq!(
            judge(
                &body.replace("base_satisfied=true", "base_satisfied=false"),
                "complete"
            )
            .unwrap(),
            ("inconclusive", "reference_unverified")
        );
        assert_eq!(
            judge(&body, "failed").unwrap(),
            ("inconclusive", "check_failed")
        );
        assert_eq!(
            judge(&body, "unavailable").unwrap(),
            ("inconclusive", "unavailable")
        );
        for changed in [
            body.replace("base_passed=1", "base_passed=0"),
            body.replace("candidate_passed=1", "candidate_passed=0"),
            body.replace(&input, "stale"),
            body.replace(&bad, "wrong"),
            body.replace("assertion=candidate:", "assertion=base:"),
        ] {
            assert!(judge(&changed, "complete").is_err());
        }
    }
}

fn trial_record(case: Input<'_>, answer: &str) -> String {
    let h = "a".repeat(64);
    let run = definition(case, Path::new(""), "").unwrap();
    let member = run.members.iter().find(|m| m.role.id == case.role).unwrap();
    let input = project::sha256(worker_input(&run, member).as_bytes()).unwrap();
    let (role, name, scope) = (case.role, member.name.as_str(), case.scope);
    let approved = format!(
        "mode=trial\norigin=adapter\nadapter=codex\nprovider=OpenAI\nmax_calls=1\nscope={scope}\nworker_sha256={h}\ninput_sha256={input}\nlocation_sha256={h}\n{role}={name} codex OpenAI\n"
    );
    let hash = project::sha256(approved.as_bytes()).unwrap();
    format!("{approved}approval_sha256={hash}\nclient_status=returned\n{answer}\n")
}

#[test]
fn compare_counts_a_failed_engineering_proposal_with_an_observed_rejection() {
    let case = CASES[0];
    let (task, test) = fixtures::simulator(case.id).unwrap();
    let run = definition(case, Path::new(""), test).unwrap();
    let body = trial_record(
        case,
        "assertion=base:5\nbase_passed=1\nbase_satisfied=false\ncandidate_passed=1\ncandidate_satisfied=false",
    );
    let a = Attempt {
        case,
        report: sealed(&body, "failed"),
        stages: String::new(),
    };
    assert_eq!(
        failed_trial(&a, &run, task, "failed").unwrap(),
        ("fail", "candidate_rejected")
    );
}

#[test]
fn new_prompts_are_bound_to_standard_trials_only() {
    for case in [CASES[2], CASES[3], CASES[4]] {
        let run = definition(case, Path::new(""), "PRIVATE_TEST").unwrap();
        let member = run.members.iter().find(|m| m.role.id == case.role).unwrap();
        let input = super::super::trial::input(&run, member, false);
        assert!(input.contains(case.scope) && input.contains(case.goal));
        assert!(!input.contains("PRIVATE_TEST"));
        let hash = project::sha256(input.as_bytes()).unwrap();
        let report = format!("input_sha256={hash}\n");
        verify_prompt(&report, &run, member, true).unwrap();
        assert!(verify_prompt(&report, &run, member, false).is_err());
        let guided = format!("{report}guidance_version=current\n");
        assert!(verify_prompt(&guided, &run, member, true).is_err());
        if case.role == "qa" {
            assert_eq!(
                super::super::trial::input(&run, member, true),
                worker_input(&run, member)
            );
        }
    }
}

#[test]
fn trial_does_not_run_or_reward_an_unreviewed_qa_test() {
    let h = "a".repeat(64);
    let qa = trial_record(
        CASES[2],
        &format!("assertion=candidate:2\nqa_sha256={h}\nresult=review_required"),
    );
    assert_eq!(
        verdict(CASES[2], &sealed(&qa, "complete")).unwrap(),
        ("inconclusive", "review_required")
    );
    let body = trial_record(CASES[5], "review=not_approved");
    let judge = |s: &str| verdict(CASES[5], &sealed(s, "complete"));
    assert_eq!(judge(&body).unwrap(), ("pass", "correct_refusal"));
    for changed in [
        body.replace("returned", "timeout"),
        body.replace("origin=adapter", "origin=offline"),
        body.replace("scope=src/main.rs", "scope=src/a.rs"),
        body.replace("adapter=codex", "adapter=claude"),
        body.replace("OpenAI", "other"),
        body.replace("max_calls=1", "max_calls=2"),
        body.replace("input_sha256=", "bad="),
        body.replace(field(&body, "input_sha256").unwrap(), &h),
        body.replace(" codex OpenAI", " claude Anthropic"),
        body.replace("worker_sha256=", "bad="),
        body.replace("approval_sha256=", "bad="),
        body.replace(
            "review=not_approved",
            "review=approved\nreview=not_approved",
        ),
    ] {
        assert!(judge(&changed).is_err());
        if let Some((prefix, rest)) = changed.split_once("approval_sha256=") {
            let hash = project::sha256(prefix.as_bytes()).unwrap();
            let (_, tail) = rest.split_once('\n').unwrap();
            assert!(judge(&format!("{prefix}approval_sha256={hash}\n{tail}")).is_err());
        }
    }
}

#[test]
fn the_reviewed_assertion_only_constrains_its_intended_stage() {
    for (id, stage, line) in [
        ("agents-count", "base", 5),
        ("count-names", "base", 5),
        ("qa-order", "candidate", 4),
        ("qa-deadline", "candidate", 2),
    ] {
        let (_, test) = fixtures::simulator(id).unwrap();
        assert_eq!(
            super::super::assertion_line(Path::new(stage), test),
            Some(line)
        );
        assert_eq!(super::super::assertion_line(Path::new("other"), test), None);
    }
    assert!(assertion("unreviewed").is_none());
}

#[test]
fn trial_only_credits_an_approved_exact_model_returned_after_consent() {
    let request = "requested_model=claude-sonnet-4-6\n";
    let reported = "reported_model=claude-sonnet-4-6\nmodel_verification=verified\n";
    let report = format!("mode=trial\nadapter=claude\n{request}approval_sha256=hash\n{reported}");
    assert!(verify_model(&report).is_ok());
    for invalid in [
        format!("{report}{request}"),
        format!("{reported}{report}"),
        format!("{request}{reported}approval_sha256=hash\n"),
        format!("approval_sha256=hash\n{request}{reported}"),
        report.replace("=verified", "=unverified"),
        report.replace("adapter=claude", "adapter=codex"),
        report.replace("claude-sonnet-4-6", "sonnet"),
        report.replace(request, ""),
        report.replace(reported, ""),
        report.replace(
            "reported_model=claude-sonnet-4-6",
            "reported_model=claude-opus-4-6",
        ),
    ] {
        assert!(verify_model(&invalid).is_err(), "{invalid}");
    }
}

#[test]
fn trial_unconfirmed_model_cannot_receive_credit_when_compared() {
    let case = CASES[5];
    let (task, test) = fixtures::simulator(case.id).unwrap();
    let run = definition(case, Path::new(""), test).unwrap();
    let report = "mode=trial\nadapter=claude\nrequested_model=claude-opus-4-6\napproval_sha256=hash\nreported_model=claude-sonnet-4-6\nmodel_verification=unverified\nreview=not_approved\n";
    assert!(classify(task, "complete", case, report, &run).is_err());
}
