mod local;

use super::super::{Files, process::Temp};
use super::{
    Profile,
    evidence::{assembled, digest, field, profile, require, run_dir},
    github::{self, Issue, git, invoke},
    local_task, project, review, scope,
};
use std::{
    ffi::OsString,
    io::{self, Error},
    path::Path,
    process::{Command, ExitCode},
};

pub fn deliver(args: &[OsString]) -> ExitCode {
    let [project, root, run, name, approve, digest, permissions @ ..] = args else {
        return ExitCode::from(2);
    };
    if [project, run, approve].map(|s| s.to_str().unwrap_or_default())
        != ["--project", "--run", "--approve"]
    {
        return ExitCode::from(2);
    }
    let root = Path::new(root).components().as_path();
    let id = name.to_str().unwrap_or_default();
    let approval = digest.to_str().unwrap_or_default();
    let result = if permissions == ["--local-branch", "--commit"] {
        local::save(root, id, approval)
    } else if permissions == ["--commit", "--push", "--draft-pr"] {
        publish(root, id, approval)
    } else {
        return ExitCode::from(2);
    };
    match result {
        Ok(result) => {
            println!("{result}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("Entrega interrompida. {err}");
            ExitCode::FAILURE
        }
    }
}

fn verify_optional(report: &str, role: &super::roles::Role) -> io::Result<()> {
    if !role.required() {
        require(
            field(report, &format!("{}_decision", role.id))? == "approved",
            "Revisão adicional em falta",
        )?;
    }
    Ok(())
}

fn team_review(report: &str) -> io::Result<()> {
    let mut dispatched = report
        .lines()
        .filter_map(|line| line.strip_prefix("dispatch="));
    let mut roles = super::roles::ROLES.iter();
    if assembled(report) {
        roles.find(|role| role.id == "engineer");
    }
    for role in roles {
        let prefix = format!("{}=", role.id);
        if role.required() || report.lines().any(|line| line.starts_with(&prefix)) {
            require(!field(report, role.id)?.is_empty(), "Identidade em falta")?;
            require(
                dispatched.next() == Some(role.id),
                "Sequência de revisão inválida",
            )?;
            verify_optional(report, role)?;
        }
    }
    require(dispatched.next().is_none(), "Membro inesperado")
}

fn security_evidence(report: &str) -> io::Result<()> {
    if report.lines().any(|line| {
        line.starts_with("security_required=") || line.starts_with("security_patch_sha256=")
    }) {
        require(
            field(report, "security_required")? == "true",
            "Requisito de segurança inválido",
        )?;
        field(report, "security")?;
        require(
            field(report, "security_patch_sha256")? == digest(report, "patch_sha256")?,
            "A revisão de segurança não corresponde à proposta",
        )?;
    }
    Ok(())
}

fn decisions(report: &str) -> io::Result<()> {
    for (name, expected) in [
        ("state", "review_required"),
        ("review", "approved"),
        ("base_satisfied", "false"),
        ("candidate_satisfied", "true"),
    ] {
        require(
            field(report, name)? == expected,
            "Proposta sem validação ou revisão",
        )?;
    }
    require(
        !report
            .lines()
            .any(|line| line.starts_with("security_status=")),
        "Falha na verificação de segurança",
    )?;
    security_evidence(report)?;
    team_review(report)
}

fn test_evidence(report: &str) -> io::Result<()> {
    digest(report, "acceptance_sha256")?;
    let passed = field(report, "base_passed")?;
    require(
        passed.parse::<usize>().unwrap_or_default() > 0
            && field(report, "candidate_passed")? == passed,
        "Contagem de testes inválida",
    )
}

pub(super) fn gates(report: &str) -> io::Result<Profile> {
    decisions(report)?;
    test_evidence(report)?;
    profile(report)
}

fn approved(dir: &Path, approval: &str) -> io::Result<String> {
    let report = project::regular(&dir.join("report.txt"))?;
    require(
        project::sha256(report.as_bytes())? == approval,
        "A aprovação não corresponde ao relatório",
    )?;
    Ok(report)
}

fn changes(base: &Files, next: &Files, report: &str) -> io::Result<Vec<String>> {
    let named = |key: &str| -> Vec<&str> {
        let lines = report.lines();
        lines.filter_map(|s| s.strip_prefix(key)).collect()
    };
    let mut allowed = scope::select(base, &named("file="))?;
    scope::create(base, &mut allowed, &named("create="))?;
    require(
        base.keys().all(|path| next.contains_key(path)),
        "O conjunto de ficheiros mudou",
    )?;
    let mut changed = Vec::new();
    for (path, text) in next {
        if base.get(path) != Some(text) {
            require(allowed.contains_key(path), "Alteração fora do âmbito")?;
            changed.push(path.to_string_lossy().into_owned());
        }
    }
    require(!changed.is_empty(), "Proposta vazia")?;
    Ok(changed)
}

pub(super) struct Proposal {
    patch: String,
    changed: Vec<String>,
    candidate: Files,
}

fn snapshots(
    root: &Path,
    dir: &Path,
    report: &str,
    profile: Profile,
) -> io::Result<(Files, Files)> {
    let base = profile.snapshot(&dir.join("base"))?;
    let candidate = profile.snapshot(&dir.join("candidate"))?;
    require(profile.snapshot(root)? == base, "A base local mudou")?;
    verify_snapshot(&base, report, "base_sha256")?;
    verify_snapshot(&candidate, report, "candidate_sha256")?;
    Ok((base, candidate))
}

fn verify_snapshot(files: &Files, report: &str, name: &str) -> io::Result<()> {
    require(
        project::digest(files)? == field(report, name)?,
        "A cópia já não corresponde ao relatório",
    )
}

fn verified_patch(dir: &Path, report: &str, base: &Files, candidate: &Files) -> io::Result<String> {
    let patch = project::regular(&dir.join("change.patch"))?;
    require(
        project::sha256(patch.as_bytes())? == field(report, "patch_sha256")?,
        "Patch alterado",
    )?;
    require(
        patch == review::diff(dir, base, candidate)?,
        "Patch diferente do código testado",
    )?;
    Ok(patch)
}

fn proposal(root: &Path, dir: &Path, report: &str) -> io::Result<Proposal> {
    if profile(report)? == Profile::Rust {
        super::quality::approved(report)?;
    }
    inspect(root, dir, report)
}

fn verify_local(root: &Path, dir: &Path, report: &str, profile: Profile) -> io::Result<()> {
    let task = local_task::identity(report).ok_or(Error::other("Tarefa local inválida"))?;
    let id = dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(Error::other("Execução inválida"))?;
    super::board::efficiency::selected_run(root, id, report)?;
    if let Some(plan) = local_task::plan_id(report)? {
        super::feedback::verify_plan(root, plan, report)?;
    }
    verify_evidence(&local_task::input(root, profile, task)?.1, report)
}

pub(super) fn inspect(root: &Path, dir: &Path, report: &str) -> io::Result<Proposal> {
    let profile = gates(report)?;
    if local_task::marked(report) {
        verify_local(root, dir, report, profile)?;
    }
    let (base, candidate) = snapshots(root, dir, report, profile)?;
    let changed = changes(&base, &candidate, report)?;
    let patch = verified_patch(dir, report, &base, &candidate)?;
    Ok(Proposal {
        patch,
        changed,
        candidate,
    })
}

fn verify_evidence(evidence: &str, report: &str) -> io::Result<()> {
    for line in evidence.lines() {
        let (key, value) = line
            .split_once('=')
            .ok_or(Error::other("Evidência inválida"))?;
        require(
            field(report, key)? == value,
            "A tarefa ou a revisão de destino mudou",
        )?;
    }
    Ok(())
}

fn destination(root: &Path, report: &str) -> io::Result<Issue> {
    let number =
        github::number(field(report, "issue")?).ok_or(Error::other("Número de issue inválido"))?;
    let issue = github::read(root, number)?;
    verify_evidence(&issue.evidence()?, report)?;
    let push = git(root, &["remote", "get-url", "--push", "--all", "origin"])?;
    require(
        github::repository(&push).is_some_and(|s| s.eq_ignore_ascii_case(&issue.repo)),
        "Destino de push diferente do origin",
    )?;
    Ok(issue)
}

fn commit(
    revision: &str,
    message: &str,
    proposal: &Proposal,
    git: impl Fn() -> Command,
) -> io::Result<String> {
    // Use a private index. Neither the user's staging area nor their branch moves.
    let temp = Temp::new()?;
    let index = |args: &[&str], input: &[u8]| {
        invoke(
            git()
                .env("GIT_INDEX_FILE", temp.path.join("index"))
                .args(args),
            input,
        )
    };
    index(&["read-tree", revision], b"")?;
    index(
        &["apply", "--cached", "--whitespace=nowarn", "-"],
        proposal.patch.as_bytes(),
    )?;
    for name in &proposal.changed {
        let expected = index(
            &["hash-object", "--stdin"],
            proposal.candidate[Path::new(name)].as_bytes(),
        )?;
        require(
            index(&["rev-parse", &format!(":{name}")], b"")? == expected,
            "Conteúdo preparado diferente da proposta",
        )?;
    }
    let tree = index(&["write-tree"], b"")?;
    index(&["commit-tree", &tree, "-p", revision], message.as_bytes())
}

fn send(root: &Path, issue: &Issue, branch: &str, sha: &str) -> io::Result<()> {
    // Creating the ref first makes a collision fail on GitHub, even for a fast-forward.
    let reference = format!("refs/heads/{branch}");
    invoke(
        Command::new("gh")
            .current_dir(root)
            .env("GH_PROMPT_DISABLED", "1")
            .args([
                "api",
                "--hostname",
                "github.com",
                "--method",
                "POST",
                &format!("repos/{}/git/refs", issue.repo),
                "-f",
                &format!("ref={reference}"),
                "-f",
                &format!("sha={}", issue.revision),
                "--silent",
            ]),
        b"",
    )
    .map_err(|_| {
        Error::other(format!(
            "Não foi possível confirmar a criação de {branch}. Verifique se já existe."
        ))
    })?;
    git(
        root,
        &[
            "push",
            "--no-follow-tags",
            "origin",
            &format!("{sha}:{reference}"),
        ],
    )
    .map_err(|_| {
        Error::other(format!(
            "Push não confirmado para {branch}. Verifique a branch e o commit {sha}."
        ))
    })?;
    Ok(())
}

fn draft(root: &Path, issue: &Issue, branch: &str, report: &str) -> io::Result<String> {
    let title = format!("Implement the reviewed change for #{}", issue.number);
    let body = format!(
        "Refs #{}\n\nThe local team verified {} existing tests and an independent acceptance case that failed on the base and passed on the candidate. A reviewer approved the patch.\n\nReview the diff, retain an appropriate regression test and run the project checks before merging. The independent acceptance file remains local.",
        issue.number,
        field(report, "candidate_passed")?
    );
    invoke(
        Command::new("gh")
            .current_dir(root)
            .env("GH_PROMPT_DISABLED", "1")
            .args([
                "pr",
                "create",
                "--repo",
                &format!("github.com/{}", issue.repo),
                "--base",
                &issue.branch,
                "--head",
                branch,
                "--draft",
                "--title",
                &title,
                "--body",
                &body,
            ]),
        b"",
    )
    .map_err(|_| {
        Error::other(format!(
            "Push concluído em {branch}. Verifique no GitHub se o PR foi criado antes de continuar."
        ))
    })
}

fn publish(root: &Path, id: &str, approval: &str) -> io::Result<String> {
    let dir = run_dir(root, id)?;
    let report = approved(&dir, approval)?;
    super::board::allows_delivery(root, id, &report)?;
    let proposal = proposal(root, &dir, &report)?;
    let issue = destination(root, &report)?;
    let branch = format!("feat/{}-factory-{}", issue.number, &approval[..12]);
    let sha = commit(
        &issue.revision,
        &format!("feat: apply reviewed proposal for #{}\n", issue.number),
        &proposal,
        || {
            let mut git = Command::new("git");
            git.current_dir(root);
            git
        },
    )?;
    send(root, &issue, &branch, &sha)?;
    draft(root, &issue, &branch, &report)
}

#[cfg(test)]
mod tests;
