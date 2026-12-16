use super::super::{
    delivery,
    evidence::{field, read_local, require, run_dir},
    github, project,
};
use super::{history::timestamp, project_dir, report};
use crate::bootstrap::utc_ms;
use std::{
    ffi::OsString,
    fs::OpenOptions,
    io::{self, Error, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    process::ExitCode,
};

const CHOICES: [&str; 3] = ["approve", "decline", "changes"];
const FILE: &str = "decision.txt";
const DATE: &str = "decision-time.tsv";

pub(super) struct Review {
    pub ready: Option<u64>,
    pub revision: String,
    pub candidate: String,
    pub patch: String,
    pub response: Response,
    pub integration: Option<super::integration::Integration>,
    pub delivery: Option<super::receipt::Delivery>,
}

pub(super) enum Response {
    Pending(Vec<(&'static str, String)>),
    Recorded(&'static str, Option<u64>),
    Delivered,
    Superseded,
    Invalid,
}

// A copied directory can have the same ID and report. Bind this local run as well.
pub(super) fn proof(root: &Path, id: &str, choice: &str, text: &str) -> io::Result<String> {
    let dir = run_dir(root, id)?.symlink_metadata()?;
    let binding = format!("{} {} {id} review {choice}\n{text}", dir.dev(), dir.ino());
    project::sha256(binding.as_bytes())
}

pub(in super::super) fn recorded(
    root: &Path,
    id: &str,
    text: &str,
) -> io::Result<Option<&'static str>> {
    let line = match read_local(root, id, FILE) {
        Ok((line, _)) => line,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let choice = CHOICES
        .into_iter()
        .find(|c| line.starts_with(&format!("{id} review {c} ")))
        .ok_or(Error::other("Decisão local inválida"))?;
    let token = proof(root, id, choice, text)?;
    require(
        line == format!("{id} review {choice} {token}\n"),
        "Decisão local desatualizada",
    )?;
    Ok(Some(choice))
}

pub(in super::super) fn allows_delivery(root: &Path, id: &str, text: &str) -> io::Result<()> {
    require(
        matches!(recorded(root, id, text)?, None | Some("approve")),
        "Entrega recusada pelo operador",
    )
}

fn date_line(root: &Path, id: &str, choice: &str, text: &str, ms: u64) -> io::Result<String> {
    let token = proof(root, id, &format!("time {choice} {ms}"), text)?;
    Ok(format!("v1\t{ms}\t{token}\n"))
}

fn decision_time(root: &Path, id: &str, choice: &str, text: &str) -> Option<u64> {
    let (line, _) = read_local(root, id, DATE).ok()?;
    let ms = timestamp(line.split('\t').nth(1)?)?;
    (line == date_line(root, id, choice, text, ms).ok()?).then_some(ms)
}

// A surviving receipt without its proposal or decision leaves the date uncertain.
pub(super) fn orphaned(root: &Path, id: &str, review: Option<&Review>) -> bool {
    if matches!(
        review.map(|r| &r.response),
        Some(Response::Recorded(..) | Response::Invalid)
    ) {
        return false;
    }
    run_dir(root, id).is_ok_and(|dir| {
        [DATE, FILE].iter().any(|name| {
            !dir.join(name)
                .symlink_metadata()
                .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
        })
    })
}

fn response(
    root: &Path,
    id: &str,
    text: &str,
    verified: Option<&'static str>,
    delivered: bool,
) -> io::Result<Response> {
    // Reuse the decision already checked for progress in this snapshot.
    let choice = match verified {
        None => recorded(root, id, text)?,
        Some("missing") => None,
        Some(choice) if CHOICES.contains(&choice) => Some(choice),
        _ => return Ok(Response::Invalid),
    };
    if let Some(choice) = choice {
        return Ok(Response::Recorded(
            choice,
            decision_time(root, id, choice, text),
        ));
    }
    if delivered {
        return Ok(Response::Delivered);
    }
    pending(root, id, text)
}

fn pending(root: &Path, id: &str, text: &str) -> io::Result<Response> {
    let receipt = run_dir(root, id)?.join(super::receipt::FILE);
    require(
        receipt
            .symlink_metadata()
            .is_err_and(|e| e.kind() == io::ErrorKind::NotFound),
        "Recibo de entrega inválido",
    )?;
    let mut options = Vec::new();
    for choice in CHOICES {
        options.push((choice, proof(root, id, choice, text)?));
    }
    Ok(Response::Pending(options))
}

pub(in super::super) fn issue_revision(text: &str) -> Option<&str> {
    github::slug(field(text, "repository").ok()?)?;
    github::number(field(text, "issue").ok()?)?;
    let revision = field(text, "revision").ok()?;
    let branch = field(text, "branch").ok()?;
    (!branch.trim().is_empty() && github::valid_revision(revision)).then_some(revision)
}

pub(in super::super) fn reviewed_revision(text: &str) -> Option<&str> {
    let complete = [
        "goal_sha256",
        "base_sha256",
        "candidate_sha256",
        "patch_sha256",
    ]
    .iter()
    .all(|key| report::digest(text, key))
        && text.lines().any(|line| line.starts_with("file=src/"))
        && !text.lines().any(|line| line.starts_with("task="));
    issue_revision(text).filter(|_| complete)
}

pub(super) fn review(
    root: &Path,
    id: &str,
    text: &str,
    verified: Option<&'static str>,
) -> Option<Review> {
    let revision = reviewed_revision(text)?.into();
    let delivery = super::receipt::read(root, id, text);
    let response =
        response(root, id, text, verified, delivery.is_some()).unwrap_or(Response::Invalid);
    Some(Review {
        revision,
        integration: super::integration::confirmed(root, id, text, &response, delivery.as_ref()),
        ready: field(text, "proposal_ready_utc_ms")
            .ok()
            .and_then(timestamp),
        candidate: field(text, "candidate_sha256").ok()?.into(),
        patch: field(text, "patch_sha256").ok()?.into(),
        delivery,
        response,
    })
}

fn confirm(root: &Path, id: &str, choice: &str, token: &str) -> io::Result<String> {
    let text = report::pending(root, id)?;
    require(reviewed_revision(&text).is_some(), "Revisão incompleta")?;
    require(
        proof(root, id, choice, &text)? == token,
        "Confirmação inválida",
    )?;
    Ok(text)
}

fn write_once(path: &Path, line: &str) -> io::Result<()> {
    OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path)?
        .write_all(line.as_bytes())
}

fn save(root: &Path, id: &str, choice: &str, token: &str) -> io::Result<()> {
    require(project_dir(root), "Projeto inválido")?;
    let dir = run_dir(root, id)?;
    let text = confirm(root, id, choice, token)?;
    delivery::inspect(root, &dir, &text)?;
    require(report::pending(root, id)? == text, "Relatório alterado")?;
    let line = format!("{id} review {choice} {token}\n");
    write_once(&dir.join(FILE), &line)?;
    // The existing decision is authoritative even if its optional date cannot be saved.
    if let Some(ms) = utc_ms()
        && let Ok(date) = date_line(root, id, choice, &text, ms)
    {
        let _ = write_once(&dir.join(DATE), &date);
    }
    Ok(())
}

pub(crate) fn decide(args: &[OsString]) -> ExitCode {
    let [
        project,
        root,
        run,
        id,
        gate,
        step,
        action,
        choice,
        confirm,
        token,
    ] = args
    else {
        return ExitCode::from(2);
    };
    let choice = choice.to_str().unwrap_or_default();
    if [project, run, gate, step, action, confirm].map(|s| s.to_str().unwrap_or_default())
        != [
            "--project",
            "--run",
            "--gate",
            "review",
            "--choice",
            "--confirm",
        ]
        || !CHOICES.contains(&choice)
    {
        return ExitCode::from(2);
    }
    let root = Path::new(root).components().as_path();
    match save(
        root,
        id.to_str().unwrap_or_default(),
        choice,
        token.to_str().unwrap_or_default(),
    ) {
        Ok(()) => {
            println!("Decisão local registada. A entrega exige uma aprovação separada.");
            ExitCode::SUCCESS
        }
        Err(_) => {
            eprintln!(
                "Decisão recusada. Verifique a revisão, os ficheiros locais e decisões anteriores."
            );
            ExitCode::FAILURE
        }
    }
}
