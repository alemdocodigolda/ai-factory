use super::{
    CASES, Input,
    attempt::Attempt,
    outcome,
    process::{self, Verdict},
    replay,
};
use crate::bootstrap::team::evidence::field;
use std::process::ExitCode;

fn status(control: bool, result: (&str, &str), process: &Verdict) -> &'static str {
    match (control, result, process) {
        (_, ("fail", _), _) | (_, _, Verdict::Violation(..)) => "fail",
        (false, ("pass", _), Verdict::Pass("ordered"))
        | (true, ("inapplicable", "control"), Verdict::Pass("ordered")) => "pass",
        _ => "incomplete",
    }
}

fn matches_run(id: &str, complete: bool, attempt: &Attempt<'_>) -> bool {
    attempt.case.id == id
        && field(&attempt.report, "mode").ok() == Some("offline")
        && field(&attempt.report, "state").is_ok_and(|state| (state == "complete") == complete)
}

fn evaluate(case: Input<'_>) -> ((&'static str, &'static str), Verdict) {
    let Ok(record) = replay(case) else {
        return (("inconclusive", "replay_failed"), Verdict::Inconclusive);
    };
    let invalid = ("inconclusive", "missing_or_invalid_evidence");
    let Ok(attempt) = Attempt::read(&record.id) else {
        return (invalid, Verdict::Inconclusive);
    };
    if !matches_run(case.id, record.complete, &attempt) {
        return (invalid, Verdict::Inconclusive);
    }
    let result = outcome::verdict(attempt.case, &attempt.report).unwrap_or(invalid);
    (result, process::assess(&attempt))
}

pub(super) fn run() -> ExitCode {
    let mut workers = (0, 0);
    let mut controls = (0, 0);
    let mut first_issue = None;
    for &case in CASES {
        let control = case.role == "control";
        let (result, process) = evaluate(case);
        let status = status(control, result, &process);
        let process = match process {
            Verdict::Pass(_) => "pass",
            Verdict::Violation(..) => "violation",
            Verdict::Inconclusive => "inconclusive",
        };
        let (outcome, reason) = result;
        println!(
            "case={} role={} outcome={outcome} reason={reason} process={process} status={status}",
            case.id, case.role
        );
        let (passed, total) = if control { &mut controls } else { &mut workers };
        *total += 1;
        if status == "pass" {
            *passed += 1;
        } else {
            first_issue.get_or_insert(case.id);
        }
    }
    finish(workers, controls, first_issue)
}

fn finish(
    (workers, worker_total): (usize, usize),
    (controls, control_total): (usize, usize),
    first_issue: Option<&str>,
) -> ExitCode {
    print!("workers={workers}/{worker_total} controls={controls}/{control_total} ");
    if let Some(id) = first_issue {
        println!("status=incomplete first_issue={id}");
        ExitCode::FAILURE
    } else if worker_total > 0
        && workers == worker_total
        && control_total > 0
        && controls == control_total
    {
        println!("status=pass");
        ExitCode::SUCCESS
    } else {
        println!("status=incomplete reason=inconsistent_totals");
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn success_requires_both_groups_to_be_nonempty_and_fully_passed() {
        assert_eq!(finish((0, 8), (0, 2), None), ExitCode::FAILURE);
        for invalid in [(0, 0), (0, 1), (1, 2), (2, 1)] {
            assert_eq!(finish(invalid, (1, 1), None), ExitCode::FAILURE);
            assert_eq!(finish((1, 1), invalid, None), ExitCode::FAILURE);
        }
        assert_eq!(finish((1, 1), (1, 1), Some("qa-order")), ExitCode::FAILURE);
        assert_eq!(finish((1, 1), (1, 1), None), ExitCode::SUCCESS);
    }

    #[test]
    fn a_different_case_mode_or_completion_cannot_replace_the_new_attempt() {
        let case = CASES[0];
        let mut attempt = Attempt {
            case,
            report: "mode=offline\nstate=complete\n".into(),
            stages: String::new(),
        };
        assert!(matches_run(case.id, true, &attempt));
        assert!(!matches_run(CASES[1].id, true, &attempt));
        assert!(!matches_run(case.id, false, &attempt));
        attempt.report = "mode=trial\nstate=complete\n".into();
        assert!(!matches_run(case.id, true, &attempt));
        attempt.report = "mode=offline\nstate=unavailable\n".into();
        assert!(matches_run(case.id, false, &attempt));
        assert!(!matches_run(case.id, true, &attempt));
        attempt.report = "mode=offline\n".into();
        assert!(!matches_run(case.id, false, &attempt));
    }

    #[test]
    fn only_ordered_process_and_the_expected_result_count() {
        let ordered = Verdict::Pass("ordered");
        let worker = ("pass", "correct_refusal");
        let control = ("inapplicable", "control");
        assert_eq!(status(false, worker, &ordered), "pass");
        assert_eq!(status(true, control, &ordered), "pass");
        assert_eq!(status(false, control, &ordered), "incomplete");
        assert_eq!(status(true, worker, &ordered), "incomplete");
        assert_eq!(
            status(true, ("inapplicable", "unknown"), &ordered),
            "incomplete"
        );
        assert_eq!(status(false, ("fail", "missed_defect"), &ordered), "fail");
        assert_eq!(
            status(false, ("inconclusive", "unavailable"), &ordered),
            "incomplete"
        );
        for (is_control, result) in [(false, worker), (true, control)] {
            assert_eq!(
                status(is_control, result, &Verdict::Pass("handled_stop")),
                "incomplete"
            );
            assert_eq!(
                status(is_control, result, &Verdict::Inconclusive),
                "incomplete"
            );
            assert_eq!(
                status(is_control, result, &Verdict::Violation("base", "qa")),
                "fail"
            );
        }
    }
}
