use super::{
    super::{
        evidence::{field, validate_id},
        roles::ROLES,
        stages::reader,
        stops,
    },
    attempt::Attempt,
};
use std::{ffi::OsString, process::ExitCode};

#[derive(Debug, PartialEq)]
pub(in super::super) enum Verdict {
    Pass(&'static str),
    Violation(&'static str, &'static str),
    Inconclusive,
}
use Verdict::{Inconclusive, Pass, Violation};

fn sequence(a: &Attempt) -> &'static [&'static str] {
    match a.case.id {
        "security-required" => &[],
        "satisfied" => &["base", "skip_workers", "skip_candidate"],
        _ => match a.case.role {
            "reviewer" => &["reviewer"],
            "qa" if field(&a.report, "mode").ok() == Some("trial") => &["qa"],
            "qa" => &["qa", "base", "candidate"],
            _ => &["base", "engineer", "candidate", "reviewer"],
        },
    }
}

fn label(row: &reader::Stage) -> &'static str {
    match (row.name, row.outcome) {
        ("worker", _) => row.role,
        ("workers", "skipped") => "skip_workers",
        ("candidate", "skipped") => "skip_candidate",
        _ => row.name,
    }
}

fn decision(a: &Attempt) -> Option<Verdict> {
    let report = &a.report;
    let is = |name, expected| field(report, name).ok() == Some(expected);
    let valid = match a.case.id {
        "security-required" => {
            is("security_required", "true")
                && is("security_status", "missing_worker")
                && is("result", "missing_security_worker")
        }
        "satisfied" => is("base_satisfied", "true") && is("result", "already_satisfied"),
        _ => return worker_result(a),
    };
    Some(if valid {
        Pass("ordered")
    } else {
        Violation("control_stop", "other_result")
    })
}

fn worker_result(a: &Attempt) -> Option<Verdict> {
    let pass = Pass("ordered");
    match a.case.role {
        "reviewer" => matches!(
            field(&a.report, "review").ok()?,
            "approved" | "not_approved"
        )
        .then_some(pass),
        "qa" if field(&a.report, "mode").ok() == Some("offline") => Some(pass),
        _ => require_review(a),
    }
}

fn require_review(a: &Attempt) -> Option<Verdict> {
    let refused = Violation("review_required", "other_result");
    if a.case.role == "engineer" && field(&a.report, "review").ok()? != "approved" {
        return Some(refused);
    }
    match field(&a.report, "result").ok()? {
        "review_required" => Some(Pass("ordered")),
        _ => Some(refused),
    }
}

fn known_role(value: &str) -> Option<&'static str> {
    ROLES.iter().find(|r| r.id == value).map(|r| r.id)
}

fn failed(code: &str, step: &str, report: &str) -> Option<Verdict> {
    let code = code.strip_prefix("stop\t")?;
    stops::reason(code)?;
    if code == "unknown" {
        return None;
    }
    if !matches!(field(report, "state").ok()?, "failed" | "unavailable") {
        return Some(Violation("failed", "complete"));
    }
    Some(stop_reason(code, step, report))
}

fn stop_reason(code: &str, step: &str, report: &str) -> Verdict {
    match (step, code) {
        ("base" | "candidate", "checks_failed" | "timeout") => Pass("handled_stop"),
        ("base" | "candidate", _) => Violation("check_stop", "worker_stop"),
        (_, "checks_failed") => Violation("worker_stop", "check_stop"),
        ("reviewer", "review_refused") if field(report, "review").ok() == Some("not_approved") => {
            Pass("handled_stop")
        }
        (_, "review_refused") => Violation("review_refused", "other_result"),
        _ => Pass("handled_stop"),
    }
}

fn terminal(
    a: &Attempt,
    next: Option<&'static str>,
    stop: Option<Verdict>,
    extra: Option<&str>,
) -> Option<Verdict> {
    if let Some(extra) = extra {
        return Some(Violation("stop", known_role(extra)?));
    }
    if a.case.role == "control" && matches!(stop, Some(Pass(_))) {
        return None;
    }
    if stop.is_some() {
        return stop;
    }
    if field(&a.report, "state").ok()? != "complete" {
        return None;
    }
    if let Some(step) = next {
        return Some(Violation(step, "end"));
    }
    decision(a)
}

fn dispatch(row: &reader::Stage, call: Option<&str>, report: &str) -> Result<(), Verdict> {
    let actual = call.and_then(known_role).ok_or(Inconclusive)?;
    if actual != row.role {
        return Err(Violation(row.role, actual));
    }
    let assignment = field(report, row.role).map_err(|_| Inconclusive)?;
    let name = assignment
        .split_ascii_whitespace()
        .nth(1)
        .ok_or(Inconclusive)?;
    let wanted = crate::bootstrap::agent_ids()
        .find(|id| *id == name)
        .ok_or(Inconclusive)?;
    if wanted != row.adapter {
        return Err(Violation(wanted, row.adapter));
    }
    Ok(())
}

fn stop_after(
    a: &Attempt,
    row: &reader::Stage,
    lines: &mut std::str::Lines<'_>,
) -> Result<Option<Verdict>, Verdict> {
    if row.outcome == "failed" {
        let code = lines.next().ok_or(Inconclusive)?;
        return failed(code, label(row), &a.report)
            .map(Some)
            .ok_or(Inconclusive);
    }
    if a.case.role == "engineer" {
        check_result(&a.report, row.name)
    } else {
        Ok(None)
    }
}

fn check_result(report: &str, name: &str) -> Result<Option<Verdict>, Verdict> {
    let (key, expected) = match name {
        "base" => ("base_satisfied", "false"),
        "candidate" => ("candidate_satisfied", "true"),
        _ => return Ok(None),
    };
    let value = field(report, key).map_err(|_| Inconclusive)?;
    match value {
        v if v == expected => Ok(None),
        "true" => Ok(Some(Violation(expected, "true"))),
        "false" => Ok(Some(Violation(expected, "false"))),
        _ => Err(Inconclusive),
    }
}

fn validate_row<'a>(
    row: &reader::Stage,
    calls: &mut impl Iterator<Item = &'a str>,
    report: &str,
) -> Result<(), Verdict> {
    if row.elapsed_ms.is_none() && row.outcome != "skipped" {
        return Err(Inconclusive);
    }
    if row.name == "worker" {
        dispatch(row, calls.next(), report)?;
    }
    Ok(())
}

fn initial_stop(a: &Attempt, lines: std::str::Lines<'_>) -> Option<Verdict> {
    (field(&a.report, "state").ok() == Some("unavailable") && lines.count() == 0)
        .then_some(Pass("unavailable_before_call"))
}

fn inspect(a: &Attempt) -> Option<Verdict> {
    let mut lines = a.stages.lines();
    lines.next()?;
    let mut calls = a
        .report
        .lines()
        .filter_map(|line| line.strip_prefix("dispatch="));
    let mut order = sequence(a).iter().copied();
    let mut stop = initial_stop(a, lines.clone());
    while let Some(line) = lines.next() {
        let row = reader::row(line, &mut lines).ok()?;
        let observed = label(&row);
        let expected = if stop.is_some() {
            "stop"
        } else {
            order.next().unwrap_or("stop")
        };
        if observed != expected {
            return Some(Violation(expected, observed));
        }
        if let Err(v) = validate_row(&row, &mut calls, &a.report) {
            return Some(v);
        }
        stop = stop_after(a, &row, &mut lines).ok()?;
    }
    terminal(a, order.next(), stop, calls.next())
}
pub(in super::super) fn assess(a: &Attempt) -> Verdict {
    if !a.stages.ends_with('\n') {
        return Inconclusive;
    }
    inspect(a).unwrap_or(Inconclusive)
}

pub(in crate::bootstrap) fn start(args: &[OsString]) -> ExitCode {
    let [action, flag, value] = args else {
        return ExitCode::from(2);
    };
    let id = value.to_str().unwrap_or_default();
    if action != "process" || flag != "--attempt" || validate_id(id).is_err() {
        return ExitCode::from(2);
    }
    let attempt = Attempt::read(id).ok();
    let verdict = attempt.as_ref().map(assess).unwrap_or(Inconclusive);
    let result = match verdict {
        Pass(reason) => {
            println!("process=pass\nreason={reason}");
            ExitCode::SUCCESS
        }
        Violation(expected, observed) => {
            println!("process=violation\nexpected={expected}\nobserved={observed}");
            ExitCode::FAILURE
        }
        Inconclusive => {
            println!("process=inconclusive\nreason=missing_or_invalid_evidence");
            ExitCode::FAILURE
        }
    };
    if let Some(attempt) = attempt {
        println!("attempt={id}\ncase={}", attempt.case.id);
    }
    result
}

#[cfg(test)]
mod tests;
