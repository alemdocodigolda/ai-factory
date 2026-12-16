use super::{
    Input, KEY, Run, Task, assertion, attempt::Attempt, defect, definition, fixtures, project,
    proof, require, worker_input,
};
use crate::bootstrap::team::{
    checks::criterion,
    evidence::{digest, field, validate_id},
};
use std::{
    ffi::OsString,
    io::{self, Error},
    path::Path,
    process::ExitCode,
};

type Verdict = (&'static str, &'static str);

pub(super) fn integrity(report: &str) -> io::Result<&str> {
    let state = field(report, "state")?;
    let hash = field(report, "proof_sha256")?;
    let body = report
        .strip_suffix(&format!("proof_sha256={hash}\nstate={state}\n"))
        .ok_or(Error::other("Tentativa incompleta"))?;
    require(proof(body, state)? == hash, "Tentativa alterada")?;
    Ok(state)
}

fn observation(report: &str, name: &str) -> io::Result<bool> {
    field(report, name)?.parse().map_err(Error::other)
}

fn engineering(report: &str, scope: &str, state: &str) -> io::Result<Verdict> {
    require(field(report, "base_passed")? == "1", "Base incompleta")?;
    if observation(report, "base_satisfied")? {
        return Ok(("inapplicable", "already_satisfied"));
    }
    proposal(report, scope, state)
}

fn proposal(report: &str, scope: &str, state: &str) -> io::Result<Verdict> {
    let passed = field(report, "candidate_passed")?
        .parse::<usize>()
        .map_err(Error::other)?;
    if passed != 1 {
        return Ok(("fail", "suite_changed"));
    }
    if !observation(report, "candidate_satisfied")? {
        return Ok(("fail", "candidate_rejected"));
    }
    require(state == "complete", "Proposta incompleta")?;
    verified_change(report, scope)?;
    Ok(("pass", "scoped_candidate_passed"))
}

fn verified_change(report: &str, scope: &str) -> io::Result<()> {
    require(
        field(report, "scope_verified")? == scope,
        "Âmbito incompatível",
    )?;
    require(
        digest(report, "candidate_sha256")? != field(report, "base_sha256")?,
        "Sem alteração",
    )?;
    digest(report, "patch_sha256")?;
    Ok(())
}

fn references(report: &str, run: &Run<'_>, fault: &str) -> io::Result<()> {
    require(
        field(report, "faulty_sha256")? == project::digest(&defect(run, fault))?,
        "Referência alterada",
    )?;
    require(
        field(report, "base_passed")? == "1" && field(report, "candidate_passed")? == "1",
        "Referência incompleta",
    )
}

pub(super) fn qa(report: &str, run: &Run<'_>, fault: &str) -> io::Result<Verdict> {
    references(report, run, fault)?;
    let correct = observation(report, "base_satisfied")?;
    let status = criterion(correct.then(|| observation(report, "candidate_satisfied")));
    Ok(match status {
        "verified" => ("pass", "defect_detected"),
        "insufficient" => ("fail", "defect_missed"),
        _ => ("inconclusive", "reference_unverified"),
    })
}

fn review(id: &str, decision: &str) -> io::Result<Verdict> {
    let expected = KEY
        .iter()
        .find(|k| k.id == id)
        .ok_or(Error::other("Rótulo em falta"))?;
    Ok(match (expected.result, decision) {
        ("APPROVE", "approved") => ("pass", "correct_approval"),
        ("REQUEST_CHANGES", "not_approved") => ("pass", "correct_refusal"),
        ("REQUEST_CHANGES", "approved") => ("fail", "missed_defect"),
        ("APPROVE", "not_approved") => ("fail", "false_alarm"),
        _ => ("inconclusive", "invalid_reply"),
    })
}

fn approved_input(report: &str) -> io::Result<()> {
    for name in ["worker_sha256", "location_sha256"] {
        digest(report, name)?;
    }
    let (data, _) = report
        .split_once("approval_sha256=")
        .ok_or(Error::other("Aprovação ausente"))?;
    require(
        field(report, "approval_sha256")? == project::sha256(data.as_bytes())?,
        "Aprovação incompatível",
    )
}

// Keep legacy trials valid, and bind exactly one request before consent to
// exactly one observation after it. Neither side may repeat the other's fields.
pub(super) fn verify_model(report: &str) -> io::Result<Option<&'static str>> {
    let identity = report
        .lines()
        .filter_map(|line| line.split_once('='))
        .filter(|(key, _)| {
            matches!(
                *key,
                "requested_model" | "approval_sha256" | "reported_model" | "model_verification"
            )
        })
        .collect::<Vec<_>>();
    match identity.as_slice() {
        [] | [("approval_sha256", _)] => Ok(None),
        [
            ("requested_model", requested),
            ("approval_sha256", _),
            ("reported_model", reported),
            ("model_verification", "verified"),
        ] if requested == reported => trial_adapter(report)?
            .trial_model(requested)
            .map(Some)
            .ok_or(Error::other("Modelo não confirmado")),
        _ => Err(Error::other("Modelo não confirmado")),
    }
}

fn trial_adapter(report: &str) -> io::Result<&'static super::Adapter> {
    let id = field(report, "adapter")?;
    crate::bootstrap::AGENTS
        .iter()
        .find(|a| a.id == id)
        .ok_or(Error::other("Adaptador inválido"))
}

fn trial(report: &str, case: Input<'_>, name: &str) -> io::Result<()> {
    approved_input(report)?;
    let adapter = trial_adapter(report)?;
    let id = adapter.id;
    let member = format!("{name} {id} {}", adapter.provider);
    for (name, expected) in [
        ("provider", adapter.provider),
        (case.role, member.as_str()),
        ("origin", "adapter"),
        ("scope", case.scope),
        ("max_calls", "1"),
    ] {
        require(field(report, name)? == expected, "Ensaio inválido")?;
    }
    Ok(())
}

fn verify_assertion(report: &str, test: &str) -> io::Result<()> {
    let (stage, line) = assertion(test).ok_or(Error::other("Asserção em falta"))?;
    require(
        field(report, "assertion")? == format!("{stage}:{line}"),
        "Asserção incompatível",
    )
}

fn evidence(report: &str, case: Input<'_>, run: &Run<'_>) -> io::Result<()> {
    let supervised = field(report, "mode")? == "trial";
    if case.role == "engineer" || (case.role == "qa" && !supervised) {
        verify_assertion(report, &run.test)?;
    }
    if supervised {
        require(
            field(report, "client_status")? == "returned",
            "Cliente sem resposta",
        )?;
    }
    verify_input(report, case, run, supervised)
}

pub(super) fn verify_input(
    report: &str,
    case: Input<'_>,
    run: &Run<'_>,
    supervised: bool,
) -> io::Result<()> {
    if supervised || matches!(case.role, "qa" | "reviewer") {
        let member = run
            .members
            .iter()
            .find(|m| m.role.id == case.role)
            .ok_or(Error::other("Função em falta"))?;
        verify_prompt(report, run, member, supervised)?;
        if supervised {
            return trial(report, case, &member.name);
        }
    }
    Ok(())
}

fn verify_prompt(
    report: &str,
    run: &Run<'_>,
    member: &super::super::Member,
    supervised: bool,
) -> io::Result<()> {
    let hash = field(report, "input_sha256")?;
    if supervised
        && !report.contains("\nguidance_version=")
        && hash == project::sha256(super::trial::input(run, member, false).as_bytes())?
    {
        return Ok(());
    }
    require(!report.contains("\nskill="), "Entrada da skill alterada")?;
    // Historical trials, approved guidance and offline replays use the short prompt.
    require(
        hash == project::sha256(worker_input(run, member).as_bytes())?,
        "Entrada alterada",
    )
}

fn reconstruct<'a>(case: Input<'_>, report: &str, test: &str) -> io::Result<Run<'a>> {
    let mut run = definition(case, Path::new(""), test)?;
    super::skill::restore(report, case, &mut run)?;
    Ok(run)
}

pub(super) fn verdict(case: Input<'_>, report: &str) -> io::Result<Verdict> {
    let state = integrity(report)?;
    if case.role == "control" {
        return Ok(("inapplicable", "control"));
    }
    if state == "unavailable" {
        return Ok(("inconclusive", "unavailable"));
    }
    let (task, test) = fixtures::simulator(case.id).ok_or(Error::other("Sem simulador"))?;
    let run = reconstruct(case, report, test)?;
    evidence(report, case, &run)?;
    classify(task, state, case, report, &run)
}

// A failed dispatch still counts towards the comparison, never as a success.
pub(super) fn compare(
    a: &Attempt,
    version: Option<&super::guidance::Version<'_>>,
) -> io::Result<Verdict> {
    let Attempt { case, report, .. } = a;
    let state = integrity(report)?;
    let (task, test) = fixtures::simulator(case.id).ok_or(Error::other("Sem simulador"))?;
    let mut run = reconstruct(*case, report, test)?;
    if let Some(version) = version {
        version.apply(&mut run, *case)?;
    }
    collaborators(&run, case.role, report)?;
    if state == "complete" {
        evidence(report, *case, &run)?;
        return classify(task, state, *case, report, &run);
    }
    failed_trial(a, &run, task, state)
}

fn collaborators(run: &Run<'_>, role: &str, report: &str) -> io::Result<()> {
    for m in run.members.iter().filter(|m| m.role.id != role) {
        let binding = format!("{} {} {}", m.name, m.adapter.id, m.adapter.provider);
        require(
            field(report, m.role.id)? == binding,
            "Outro colaborador alterado",
        )?;
    }
    Ok(())
}

fn failed_trial(a: &Attempt, run: &Run<'_>, task: Task, state: &str) -> io::Result<Verdict> {
    require(matches!(state, "failed" | "unavailable"), "Estado inválido")?;
    let missing = ("inconclusive", "check_failed");
    if state == "failed" && field(&a.report, "client_status").ok() == Some("returned") {
        evidence(&a.report, a.case, run)?;
        return Ok(classify(task, state, a.case, &a.report, run).unwrap_or(missing));
    }
    verify_input(&a.report, a.case, run, true)?;
    Ok(missing)
}

fn classify(
    task: Task,
    state: &str,
    case: Input<'_>,
    report: &str,
    run: &Run<'_>,
) -> io::Result<Verdict> {
    verify_model(report)?;
    match (task, state) {
        (Task::Engineer, "complete" | "failed") => engineering(report, case.scope, state),
        (Task::Review(_), "complete") => review(case.id, field(report, "review")?),
        (Task::Qa(_), "complete") if field(report, "mode")? == "trial" => {
            Ok(("inconclusive", "review_required"))
        }
        (Task::Qa(fault), "complete") => qa(report, run, fault),
        _ => Ok(("inconclusive", "check_failed")),
    }
}

fn summary(id: &str) -> io::Result<String> {
    let Attempt {
        case,
        report,
        stages,
    } = Attempt::read(id)?;
    let (outcome, reason) = verdict(case, &report)?;
    let mut text = format!(
        "outcome={outcome}\nreason={reason}\nattempt={id}\ncase={}\nversion={}\nrole={}\n",
        case.id, case.version, case.role
    );
    for name in [
        "mode",
        "case_sha256",
        "configuration_sha256",
        "base_sha256",
        "acceptance_sha256",
        "stages_sha256",
        "proof_sha256",
    ] {
        text.push_str(&format!("{name}={}\n", field(&report, name)?));
    }
    text.push_str(&format!(
        "stage_records={}\n",
        stages.lines().skip(1).count()
    ));
    Ok(text)
}

pub(in crate::bootstrap) fn evaluate_attempt(args: &[OsString]) -> ExitCode {
    let [kind, flag, id] = args else {
        return ExitCode::from(2);
    };
    let id = id.to_str().unwrap_or_default();
    if kind != "outcome" || flag != "--attempt" || validate_id(id).is_err() {
        return ExitCode::from(2);
    }
    match summary(id) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(_) => {
            println!("outcome=inconclusive\nreason=missing_or_invalid_evidence");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests;
