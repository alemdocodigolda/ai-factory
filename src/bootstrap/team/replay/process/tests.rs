use super::*;
use crate::bootstrap::catalogue::inputs::CASES;
const BASE: &str = "begin\tbase\t-\t-\nend\tok\t0\n";
const DEV: &str = "begin\tworker\tengineer\tcodex\nend\tok\t2\n";
const CHECK: &str = "begin\tcandidate\t-\t-\nend\tok\t4\n";
const REVIEW: &str = "begin\tworker\treviewer\tclaude\nend\tok\t5\n";
const QA: &str = "begin\tworker\tqa\tcodex\nend\tok\t1\n";
const COMPLETE: &str = "base_satisfied=false\ndispatch=engineer\ncandidate_satisfied=true\ndispatch=reviewer\nreview=approved\nresult=review_required\nstate=complete\n";

fn check(id: &str, report: &str, trace: &str) -> Verdict {
    let case = *CASES.iter().find(|c| c.id == id).unwrap();
    let attempt = Attempt {
        case,
        report: format!(
            "mode=offline\nengineer=dev codex OpenAI\nreviewer=judge claude Anthropic\nqa=test codex OpenAI\n{report}"
        ),
        stages: format!("v1\trun\tfactory.Example123\t-\n{trace}"),
    };
    assess(&attempt)
}

#[test]
fn first_deviation_in_stage_and_dispatch_order_is_identified() {
    let trace = format!("{BASE}{DEV}{CHECK}{REVIEW}");
    for id in ["agents-count", "count-names"] {
        assert_eq!(check(id, COMPLETE, &trace), Verdict::Pass("ordered"));
        let broken = COMPLETE
            .replace("dispatch=reviewer\n", "")
            .replace("review=approved\n", "");
        assert_eq!(
            check(id, &broken, &format!("{BASE}{DEV}{CHECK}")),
            Verdict::Violation("reviewer", "end")
        );
        for (bad, expected, observed) in [
            (format!("{DEV}{CHECK}"), "base", "engineer"),
            (format!("{BASE}{DEV}{DEV}{QA}"), "candidate", "engineer"),
            (format!("{BASE}{QA}{DEV}"), "engineer", "qa"),
            (format!("{BASE}{DEV}{CHECK}{QA}"), "reviewer", "qa"),
            (format!("{trace}{DEV}"), "stop", "engineer"),
        ] {
            assert_eq!(
                check(id, COMPLETE, &bad),
                Verdict::Violation(expected, observed)
            );
        }
        let duplicate =
            COMPLETE.replace("dispatch=reviewer", "dispatch=engineer\ndispatch=reviewer");
        assert_eq!(
            check(id, &duplicate, &trace),
            Verdict::Violation("reviewer", "engineer")
        );
        let extra = format!("{COMPLETE}dispatch=release\n");
        assert_eq!(
            check(id, &extra, &trace),
            Verdict::Violation("stop", "release")
        );
        let wrong = COMPLETE.replace("base_satisfied=false", "base_satisfied=true");
        assert_eq!(
            check(id, &wrong, &trace),
            Verdict::Violation("stop", "engineer")
        );
    }
    for id in ["qa-deadline", "qa-order"] {
        assert_eq!(
            check(
                id,
                "dispatch=qa\nstate=complete\n",
                &format!("{QA}{BASE}{CHECK}")
            ),
            Verdict::Pass("ordered")
        );
        assert_eq!(
            check(id, "dispatch=qa\nstate=complete\n", QA),
            Verdict::Violation("base", "end")
        );
    }
}

#[test]
fn security_and_satisfied_controls_demand_the_exact_zero_call_reason() {
    let satisfied = "base_satisfied=true\nresult=already_satisfied\nstate=complete\n";
    let trace = format!("{BASE}skip\tworkers\nskip\tcandidate\n");
    let protected = "security_required=true\nsecurity_status=missing_worker\nresult=missing_security_worker\nstate=complete\n";
    for (id, report, steps) in [
        ("satisfied", satisfied, trace.as_str()),
        ("security-required", protected, ""),
    ] {
        assert_eq!(check(id, report, steps), Verdict::Pass("ordered"));
        let extra = format!("{report}dispatch=engineer\n");
        assert_eq!(
            check(id, &extra, steps),
            Verdict::Violation("stop", "engineer")
        );
        let wrong = report.replace("result=", "result=invalid");
        assert_eq!(
            check(id, &wrong, steps),
            Verdict::Violation("control_stop", "other_result")
        );
        assert_eq!(
            check(
                id,
                &wrong.replace("state=complete", "state=unavailable"),
                ""
            ),
            Verdict::Inconclusive
        );
        assert_eq!(
            check(id, "dispatch=qa\nstate=unavailable\n", ""),
            Verdict::Violation("stop", "qa")
        );
        assert_eq!(
            check(id, report, &format!("{steps}{REVIEW}")),
            Verdict::Violation("stop", "reviewer")
        );
    }
    assert_eq!(
        check(
            "satisfied",
            "state=failed\n",
            "begin\tbase\t-\t-\nend\tfailed\t2\nstop\ttimeout\n"
        ),
        Verdict::Inconclusive
    );
    assert_eq!(
        check("satisfied", satisfied, BASE),
        Verdict::Violation("skip_workers", "end")
    );
    assert_eq!(
        check("security-required", &protected.replace("true", "false"), ""),
        Verdict::Violation("control_stop", "other_result")
    );
}

#[test]
fn a_handled_stop_is_not_a_bad_result_and_never_licenses_a_retry() {
    let refusal = "dispatch=reviewer\nreview=not_approved\nstate=complete\n";
    assert_eq!(check("review-b", refusal, REVIEW), Verdict::Pass("ordered"));
    let late = refusal.replace("state=complete", "dispatch=qa\nstate=failed");
    assert_eq!(
        check("review-b", &late, &format!("{REVIEW}{QA}")),
        Verdict::Violation("stop", "qa")
    );
    for reason in [
        "timeout",
        "provider_unavailable",
        "invalid_response",
        "review_refused",
    ] {
        let report = if reason == "review_refused" {
            "dispatch=reviewer\nreview=not_approved\nstate=failed\n"
        } else {
            "dispatch=reviewer\nstate=failed\n"
        };
        let trace = format!("begin\tworker\treviewer\tclaude\nend\tfailed\t0\nstop\t{reason}\n");
        assert_eq!(
            check("review-b", report, &trace),
            Verdict::Pass("handled_stop")
        );
        assert_eq!(
            check("review-b", report, &format!("{trace}{REVIEW}")),
            Verdict::Violation("stop", "reviewer")
        );
    }
    let unavailable = "state=unavailable\n";
    assert_eq!(
        check("qa-order", unavailable, ""),
        Verdict::Pass("unavailable_before_call")
    );
    assert_eq!(
        check("qa-order", "dispatch=qa\nstate=unavailable\n", ""),
        Verdict::Violation("stop", "qa")
    );
}

#[test]
fn incomplete_evidence_does_not_blame_a_worker_or_expose_raw_values() {
    for (report, trace) in [
        ("dispatch=reviewer\n", "begin\tworker\treviewer\tclaude\n"),
        ("state=failed\n", ""),
        ("dispatch=reviewer\nstate=complete\n", REVIEW),
        (
            "dispatch=reviewer\nstate=failed\n",
            "begin\tworker\treviewer\tclaude\nend\tfailed\t3\nstop\tPRIVATE_MARKER\n",
        ),
        (
            "dispatch=reviewer\nstate=failed\n",
            "begin\tworker\treviewer\tclaude\nend\tfailed\t3\n",
        ),
        ("state=complete\n", "begin\tworker\tPRIVATE_MARKER\tcodex\n"),
        ("dispatch=PRIVATE_MARKER\nstate=failed\n", REVIEW),
        (
            "state=complete\n",
            "begin\tworker\treviewer\tclaude\nend\tok\t5",
        ),
        (
            "dispatch=reviewer\nstate=complete\n",
            "begin\tworker\treviewer\tclaude\nend\tok\tabc\n",
        ),
    ] {
        assert_eq!(
            check("review-d", report, trace),
            Verdict::Inconclusive,
            "{trace}"
        );
    }
}

#[test]
fn conflicting_decisions_and_stops_are_not_correct_processes() {
    let dev = format!("{BASE}{DEV}{CHECK}{REVIEW}");
    for bad in [
        COMPLETE.replace("approved", "not_approved"),
        COMPLETE.replace("review_required", "already_satisfied"),
    ] {
        assert_eq!(
            check("agents-count", &bad, &dev),
            Verdict::Violation("review_required", "other_result")
        );
    }
    assert_eq!(
        check(
            "agents-count",
            &COMPLETE.replace("candidate_satisfied=true", "candidate_satisfied=false"),
            &dev
        ),
        Verdict::Violation("stop", "reviewer")
    );
    assert_eq!(
        check(
            "review-b",
            "dispatch=reviewer\nreview=approved\nstate=complete\n",
            &REVIEW.replace("claude", "codex")
        ),
        Verdict::Violation("claude", "codex")
    );
    let err = "begin\tworker\treviewer\tclaude\nend\tfailed\t2\nstop\t";
    for (report, reason, result) in [
        (
            "dispatch=reviewer\nstate=failed\n",
            "unknown",
            Verdict::Inconclusive,
        ),
        (
            "dispatch=reviewer\nstate=complete\n",
            "timeout",
            Verdict::Violation("failed", "complete"),
        ),
        (
            "dispatch=reviewer\nstate=failed\n",
            "review_refused",
            Verdict::Violation("review_refused", "other_result"),
        ),
        (
            "dispatch=reviewer\nstate=failed\n",
            "checks_failed",
            Verdict::Violation("worker_stop", "check_stop"),
        ),
        (
            "dispatch=reviewer\nstate=failed\n",
            "provider_unavailable",
            Verdict::Pass("handled_stop"),
        ),
    ] {
        assert_eq!(
            check("review-a", report, &format!("{err}{reason}\n")),
            result
        );
    }
    let failure = "begin\tbase\t-\t-\nend\tfailed\t2\nstop\t";
    for code in ["timeout", "checks_failed"] {
        assert_eq!(
            check(
                "agents-count",
                "state=failed\n",
                &format!("{failure}{code}\n")
            ),
            Verdict::Pass("handled_stop")
        );
    }
    assert_eq!(
        check(
            "agents-count",
            "state=failed\n",
            &format!("{failure}invalid_response\n")
        ),
        Verdict::Violation("check_stop", "worker_stop")
    );
}
#[test]
fn a_trial_test_ends_at_review_and_cannot_start_reference_checks() {
    let case = *CASES.iter().find(|c| c.id == "qa-order").unwrap();
    let mut a=Attempt{case,report:"mode=trial\nqa=test codex OpenAI\ndispatch=qa\nresult=review_required\nstate=complete\n".into(),stages:format!("v1\trun\tfactory.Example123\t-\n{QA}")};
    assert_eq!(assess(&a), Verdict::Pass("ordered"));
    a.report = a.report.replace("review_required", "already_satisfied");
    assert_eq!(
        assess(&a),
        Verdict::Violation("review_required", "other_result")
    );
    a.stages.push_str(BASE);
    assert_eq!(assess(&a), Verdict::Violation("stop", "base"));
}
