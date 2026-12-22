use super::super::{
    Profile, board, delivery,
    evidence::{field, profile, read_local, require, valid_digest},
    github, local_task,
    project::sha256,
    stages::reader::{self, Record},
};
use super::Observation;
use std::{
    io::{self, Error},
    path::Path,
};

const MISSING: &str = "missing";

fn unavailable(err: &Error) -> &'static str {
    if err.kind() == io::ErrorKind::NotFound {
        MISSING
    } else {
        "stale"
    }
}

fn reference(text: &str, key: &str) -> String {
    let value = field(text, key)
        .ok()
        .filter(|v| valid_digest(v))
        .unwrap_or(MISSING);
    format!("{key}={value}")
}

fn checks(text: &str, rows: &mut Vec<String>) {
    for stage in ["base", "candidate"] {
        let passed = field(text, &format!("{stage}_passed"))
            .ok()
            .and_then(|n| n.parse::<u64>().ok());
        let satisfied = field(text, &format!("{stage}_satisfied"))
            .ok()
            .and_then(|s| s.parse::<bool>().ok());
        rows.push(format!(
            "{stage}_passed={}",
            passed.map_or(MISSING.into(), |n| n.to_string())
        ));
        rows.push(format!(
            "{stage}_satisfied={}",
            satisfied.map_or(MISSING.into(), |b| b.to_string())
        ));
    }
}

pub(super) fn local_fields(text: &str) -> Option<[String; 2]> {
    let (id, version) = local_task::version(text)?;
    Some([
        format!("local_task=local:{id}"),
        format!("task_version={version}"),
    ])
}

fn identity(text: &str, rows: &mut Vec<String>) -> io::Result<()> {
    let repo = field(text, "repository").ok().and_then(github::slug);
    let issue = field(text, "issue").ok().and_then(github::number);
    if let Some((repo, number)) = repo.zip(issue) {
        rows.push(format!(
            "repository_sha256={}",
            sha256(repo.to_ascii_lowercase().as_bytes())?
        ));
        rows.push(format!("issue={number}"));
    } else {
        rows.push("issue=missing".into());
    }
    let revision = if let Some(local) = local_fields(text) {
        rows.extend(local);
        field(text, "revision")?
    } else {
        board::issue_revision(text).unwrap_or(MISSING)
    };
    rows.push(format!("revision={revision}"));
    let files = paths(text);
    rows.push(format!(
        "scope_sha256={}",
        if files.is_empty() {
            MISSING.into()
        } else {
            sha256(files.join("\0").as_bytes())?
        }
    ));
    Ok(())
}

fn paths(text: &str) -> Vec<&str> {
    let mut files = text
        .lines()
        .filter_map(|line| line.strip_prefix("file="))
        .collect::<Vec<_>>();
    files.sort_unstable();
    files
}

pub(super) fn human(root: &Path, run: &str, text: &str) -> &'static str {
    match board::recorded(root, run, text) {
        Ok(Some(choice))
            if delivery::gates(text).is_ok() && board::reviewed_revision(text).is_some() =>
        {
            choice
        }
        Ok(None) => MISSING,
        _ => "stale",
    }
}

fn decisions(root: &Path, run: &str, text: &str, rows: &mut Vec<String>) {
    let worker = match field(text, "review") {
        Ok("approved") => "approved",
        Ok("not_approved") => "not_approved",
        _ => MISSING,
    };
    let human = human(root, run, text);
    rows.push(format!("worker_review={worker}"));
    rows.push(format!("human_decision={human}"));
}

fn linked(root: &Path, id: &str, text: &str, file: &str, key: &str) -> io::Result<String> {
    let (data, _) = read_local(root, id, file)?;
    require(
        sha256(data.as_bytes())? == field(text, key)?,
        "Referência desatualizada",
    )?;
    Ok(data)
}

fn same_fields(text: &str, other: &str, keys: &[&str]) -> io::Result<()> {
    for key in keys {
        require(
            field(other, key)? == field(text, key)?,
            "Referência diferente",
        )?;
    }
    Ok(())
}

fn issue_matches(text: &str, plan: &str) -> io::Result<()> {
    require(
        board::issue_revision(text).is_some(),
        "Identidade incompleta",
    )?;
    require(
        valid_digest(field(text, "goal_sha256")?),
        "Objetivo inválido",
    )?;
    same_fields(
        text,
        plan,
        &[
            "profile",
            "issue",
            "repository",
            "branch",
            "revision",
            "goal_sha256",
            "base_sha256",
        ],
    )
}

fn plan_origin(root: &Path, id: &str, text: &str, plan: &str) -> io::Result<()> {
    if !local_task::marked(text) {
        return issue_matches(text, plan);
    }
    let project = super::super::stages::clock::project_id(root)?;
    require(
        field(text, "project_sha256")? == project && field(text, "plan_id")? == id,
        "Plano de outro projeto ou tentativa",
    )?;
    local_matches(text, plan)
}

fn local_matches(text: &str, plan: &str) -> io::Result<()> {
    require(
        local_task::identity(text).is_some(),
        "Identidade local inválida",
    )?;
    same_fields(
        text,
        plan,
        &[
            "profile",
            "local_task",
            "project_sha256",
            "revision",
            "task_sha256",
            "base_sha256",
            "plan_id",
        ],
    )?;
    require(
        field(text, "task_review_sha256")? == field(plan, "review_sha256")?,
        "Revisão diferente",
    )
}

pub(in crate::bootstrap::team) fn verify_plan(root: &Path, id: &str, text: &str) -> io::Result<()> {
    let plan = linked(root, id, text, "plan.txt", "plan_sha256")?;
    let review = linked(root, id, text, "review.txt", "review_sha256")?;
    let test = match profile(text)? {
        Profile::Rust => "acceptance.rs",
        Profile::Node => "acceptance.test.mjs",
    };
    linked(root, id, text, test, "acceptance_sha256")?;
    plan_origin(root, id, text, &plan)?;
    require(paths(&plan) == paths(text), "Âmbito diferente")?;
    same_fields(text, &review, &["plan_sha256", "acceptance_sha256"])
}

fn stages(rows: &mut Vec<String>, phase: &str, id: &str, record: Record) {
    for stage in record.rows {
        let ms = stage.elapsed_ms.map_or(MISSING.into(), |n| n.to_string());
        rows.push(format!(
            "phase={phase} attempt={id} stage={} role={} adapter={} outcome={} elapsed_ms={ms}",
            stage.name, stage.role, stage.adapter, stage.outcome
        ));
    }
}

fn linked_plan(root: &Path, id: &str, text: &str, rows: &mut Vec<String>) {
    if let Err(e) = verify_plan(root, id, text) {
        rows.push(format!("plan={}", unavailable(&e)));
        return;
    }
    rows.push("plan=verified".into());
    rows.push(format!("plan_id={id}"));
    let trace = read_local(root, id, "stages-v1.tsv")
        .and_then(|(data, _)| reader::parse(&data, "plan", id));
    match trace {
        Ok(trace) => stages(rows, "plan", id, trace),
        Err(e) => rows.push(format!("plan_stages={}", unavailable(&e))),
    }
}

fn trace(root: &Path, run: &str, text: &str, rows: &mut Vec<String>) {
    match reader::read(root, run) {
        Ok(data) => {
            if let Some(id) = &data.plan {
                linked_plan(root, id, text, rows);
            } else {
                rows.push("plan=missing".into());
            }
            rows.push("stages=recorded".into());
            stages(rows, "run", run, data);
        }
        Err(e) => {
            rows.push(format!("stages={}", unavailable(&e)));
            rows.push("plan=missing".into());
        }
    }
}

pub(super) fn summary(
    root: &Path,
    run: &str,
    text: &str,
    hash: &str,
    id: &str,
    note: &Observation,
) -> io::Result<String> {
    let profile = profile(text).map_or(MISSING.into(), |p| format!("{p:?}"));
    let mut rows = vec![
        format!("run={run}"),
        format!("report_sha256={hash}"),
        format!("feedback_id={id}"),
        format!("profile={profile}"),
        format!("state={}", field(text, "state")?),
        format!("category={}", note.category),
        format!("role={}", note.role.as_deref().unwrap_or(MISSING)),
        format!("criterion={}", note.criterion.as_deref().unwrap_or(MISSING)),
    ];
    for key in [
        "base_sha256",
        "candidate_sha256",
        "patch_sha256",
        "plan_sha256",
        "review_sha256",
        "acceptance_sha256",
    ] {
        rows.push(reference(text, key));
    }
    identity(text, &mut rows)?;
    checks(text, &mut rows);
    decisions(root, run, text, &mut rows);
    trace(root, run, text, &mut rows);
    Ok(rows.join("\n"))
}
