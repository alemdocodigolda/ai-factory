use super::super::{
    delivery,
    evidence::{digest, field, read_local, require, run_dir},
    local_task, project,
    stages::clock::project_id,
};
use super::{project_dir, report};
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

pub(super) struct Review {
    pub revision: String,
    pub candidate: String,
    pub patch: String,
    pub response: Response,
}

pub(super) enum Response {
    Pending(Vec<(&'static str, String)>),
    Recorded(&'static str),
    Invalid,
}

// A copied directory can have the same ID and report. Bind this local run as well.
fn proof(root: &Path, id: &str, choice: &str, text: &str) -> io::Result<String> {
    if local_task::marked(text) {
        require(
            field(text, "project_sha256")? == project_id(root)?,
            "Projeto diferente",
        )?;
    }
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
        !local_task::marked(text),
        "Uma tarefa local não permite a entrega no GitHub.",
    )?;
    require(
        matches!(recorded(root, id, text)?, None | Some("approve")),
        "Entrega recusada pelo operador",
    )
}

fn response(root: &Path, id: &str, text: &str) -> io::Result<Response> {
    if let Some(choice) = recorded(root, id, text)? {
        return Ok(Response::Recorded(choice));
    }
    let mut options = Vec::new();
    for choice in CHOICES {
        options.push((choice, proof(root, id, choice, text)?));
    }
    Ok(Response::Pending(options))
}

pub(in super::super) fn issue_revision(text: &str) -> Option<&str> {
    let (_, issue) = report::task_key(text, "");
    issue?;
    let revision = field(text, "revision").ok()?;
    let branch = field(text, "branch").ok()?;
    (!branch.trim().is_empty()
        && revision.len() == 40
        && revision.bytes().all(|b| b.is_ascii_hexdigit()))
    .then_some(revision)
}

pub(in super::super) fn reviewed_revision(text: &str) -> Option<&str> {
    let revision = if local_task::marked(text) {
        local_task::identity(text)?;
        field(text, "revision").ok()?
    } else {
        digest(text, "goal_sha256").ok()?;
        issue_revision(text)?
    };
    let complete = ["base_sha256", "candidate_sha256", "patch_sha256"]
        .iter()
        .all(|key| report::digest(text, key))
        && text.lines().any(|line| line.starts_with("file=src/"))
        && !text.lines().any(|line| line.starts_with("task="));
    complete.then_some(revision)
}

pub(super) fn review(root: &Path, id: &str, text: &str) -> Option<Review> {
    Some(Review {
        revision: reviewed_revision(text)?.into(),
        candidate: field(text, "candidate_sha256").ok()?.into(),
        patch: field(text, "patch_sha256").ok()?.into(),
        response: response(root, id, text).unwrap_or(Response::Invalid),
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

fn save(root: &Path, id: &str, choice: &str, token: &str) -> io::Result<()> {
    require(project_dir(root), "Projeto inválido")?;
    let dir = run_dir(root, id)?;
    let text = confirm(root, id, choice, token)?;
    delivery::inspect(root, &dir, &text)?;
    require(report::pending(root, id)? == text, "Relatório alterado")?;
    let line = format!("{id} review {choice} {token}\n");
    OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(dir.join(FILE))?
        .write_all(line.as_bytes())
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
