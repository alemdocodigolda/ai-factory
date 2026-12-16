use super::{Proposal, approved, commit, field, invoke, local_task, proposal, require, run_dir};
use crate::bootstrap::team::board;
use std::{
    fs::OpenOptions,
    io::{self, Error, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

fn verified(root: &Path, id: &str, dir: &Path, approval: &str) -> io::Result<(String, Proposal)> {
    let report = approved(dir, approval)?;
    require(
        local_task::identity(&report).is_some()
            && board::recorded(root, id, &report)? == Some("approve"),
        "É necessária uma decisão de aprovação desta tarefa local.",
    )?;
    let revision = field(&report, "revision")?;
    Ok((revision.into(), proposal(root, dir, &report)?))
}

// Lock HEAD and the target together. A symbolic target must never redirect a write.
fn transaction(root: &Path, revision: &str, action: &str) -> io::Result<()> {
    invoke(
        local_task::git(root).args(["update-ref", "--stdin"]),
        format!("verify HEAD {revision}\noption no-deref\n{action}\n").as_bytes(),
    )?;
    Ok(())
}

fn reserve(root: &Path, dir: &Path, revision: &str, branch: &str) -> io::Result<std::fs::File> {
    let reference = format!("refs/heads/{branch}");
    transaction(root, revision, &format!("verify {reference}"))
        .map_err(|_| Error::other(format!("Verifique a revisão e se {branch} já existe.")))?;
    invoke(local_task::git(root).args(["var", "GIT_AUTHOR_IDENT"]), b"")
        .map_err(|_| Error::other("Confirme a identidade Git local do projeto."))?;
    let mut receipt = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(dir.join("delivery.txt"))
        .map_err(|_| {
            Error::other("Não foi possível reservar a entrega. Verifique delivery.txt.")
        })?;
    writeln!(receipt, "branch={branch}")?;
    Ok(receipt)
}

pub(super) fn save(root: &Path, id: &str, approval: &str) -> io::Result<String> {
    let dir = run_dir(root, id)?;
    let (revision, proposal) = verified(root, id, &dir, approval)?;
    let branch = format!("feat/local-{}", &approval[..12]);
    let mut receipt = reserve(root, &dir, &revision, &branch)?;
    let sha = commit(
        &revision,
        "feat: apply reviewed local proposal\n",
        &proposal,
        || local_task::git(root),
    )?;
    writeln!(receipt, "commit={sha}")?;
    receipt.sync_all()?;
    verified(root, id, &dir, approval)?;
    transaction(
        root,
        &revision,
        &format!("create refs/heads/{branch} {sha}"),
    )
    .map_err(|_| {
        Error::other(format!(
            "Criação não confirmada. Verifique {branch} e o commit {sha}."
        ))
    })?;
    Ok(format!("branch={branch}\ncommit={sha}"))
}
