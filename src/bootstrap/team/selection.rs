mod record;
use super::{
    Member,
    evidence::{field, valid_digest},
    github, plan,
    preview::{self, Assignment, Job, Selection},
    project,
    replay::trial,
    stops,
};
use std::{
    ffi::OsString,
    fs::File,
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::ExitCode,
};

pub fn select(args: &[OsString]) -> ExitCode {
    let [flag, hash, options @ ..] = args else {
        return ExitCode::from(2);
    };
    let Some(hash) = hash
        .to_str()
        .filter(|h| flag == "--approve" && valid_digest(h))
    else {
        return ExitCode::from(2);
    };
    match preview::prepare(options).and_then(|s| launch(s, hash)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Seleção interrompida. {}", stops::describe(&e));
            ExitCode::FAILURE
        }
    }
}

fn launch(s: Selection<'_>, hash: &str) -> io::Result<()> {
    let mut file = reserve(s.root, hash, &s.selection_sha256)?;
    record::start(&mut file, &s)?;
    println!("selection_sha256={hash}");
    let approval = Approval {
        record: file.try_clone()?,
        workers: s.workers,
        limit: s.max_calls,
        used: 0,
    };
    let outcome = execute(s.root, s.job, approval);
    record::finish(&mut file, s.root, &outcome)?;
    if let Some(approval) = s.guidance {
        approval.record(s.root, hash, &mut file)?;
    }
    outcome
}

fn verify(root: &Path, job: &Job<'_>) -> io::Result<()> {
    match job {
        Job::Plan(input, _) => input.verify(root),
        Job::Qa(task, ..) => task.inputs.verify(root),
        Job::Run(run, ..) => match &run.evidence {
            None => Ok(()),
            Some(text) => current_issue(root, text),
        },
    }
}

fn execute(root: &Path, job: Job<'_>, approval: Approval) -> io::Result<()> {
    verify(root, &job).map_err(|_| stops::APPROVAL.error())?;
    match job {
        Job::Plan(input, members) => {
            let product = plan::member(&members, "product")?;
            let architect = plan::member(&members, "architect")?;
            plan::execute(root, &input, product, architect, Some(approval))
        }
        Job::Qa(task, path, members) => {
            task.generate(root, &path, plan::member(&members, "qa")?, Some(approval))
        }
        Job::Run(run, plan, protected) => run.start(plan, protected, Some(approval)),
    }
}

fn current_issue(root: &Path, evidence: &str) -> io::Result<()> {
    let n = github::number(field(evidence, "issue")?).ok_or_else(|| stops::APPROVAL.error())?;
    let issue = github::read(root, n)?;
    super::evidence::require(evidence.starts_with(&issue.evidence()?), "Issue alterada")
}

pub(super) struct Approval {
    pub(super) record: File,
    workers: Vec<Assignment>,
    limit: usize,
    used: usize,
}

// Exclusive creation consumes the consent even if the stage is interrupted.
fn reserve(root: &Path, approval: &str, selection: &str) -> io::Result<File> {
    if !valid_digest(approval) || approval != selection {
        return Err(stops::APPROVAL.error());
    }
    let path = project::factory_dir(root)?.join(format!("selection-{selection}.tsv"));
    File::options()
        .create_new(true)
        .write(true)
        .read(true)
        .mode(0o600)
        .open(path)
        .map_err(|_| stops::APPROVAL.error())
}

impl Approval {
    fn consume(&mut self, role: &str) -> io::Result<&Assignment> {
        let Some(worker) = self
            .workers
            .get(self.used)
            .filter(|w| w.role == role && self.used < self.limit)
        else {
            writeln!(self.record, "blocked=allowance")?;
            return Err(stops::APPROVAL.error());
        };
        self.used += 1;
        Ok(worker)
    }

    pub(super) fn authorize(
        &mut self,
        member: &Member,
    ) -> io::Result<(&mut File, Option<PathBuf>, Option<&'static str>)> {
        let role = member.role.id;
        let adapter = member.adapter;
        let worker = self.consume(role)?;
        let model = worker.model;
        let path = adapter.path();
        if path.is_none() || trial::identity(adapter, path.as_deref(), model)? != worker.identity {
            writeln!(self.record, "blocked=identity")?;
            return Err(stops::APPROVAL.error());
        }
        writeln!(
            self.record,
            "dispatch={role}\t{}\t{}\t{}\t{}",
            member.name,
            adapter.id,
            adapter.provider,
            model.unwrap_or("-")
        )?;
        Ok((&mut self.record, path, model))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bootstrap::process::Temp;

    #[test]
    fn exclusive_selection_is_consumed_on_failure_and_on_interruption() {
        let dir = Temp::new().unwrap();
        let hash = "a".repeat(64);
        assert!(reserve(&dir.path, &hash, &"b".repeat(64)).is_err());
        assert!(reserve(&dir.path, "../fake", "../fake").is_err());
        assert!(!dir.path.join(".factory").exists());
        let record = reserve(&dir.path, &hash, &hash).unwrap();
        assert!(reserve(&dir.path, &hash, &hash).is_err());
        drop(record);
        assert!(reserve(&dir.path, &hash, &hash).is_err());
    }

    #[test]
    fn every_worker_requires_the_next_assignment_and_remaining_allowance() {
        let dir = Temp::new().unwrap();
        let hash = "a".repeat(64);
        let workers = ["product", "architect"].map(|role| Assignment {
            role,
            model: None,
            identity: hash.clone(),
        });
        let mut approval = Approval {
            record: reserve(&dir.path, &hash, &hash).unwrap(),
            workers: Vec::from(workers),
            limit: 1,
            used: 0,
        };
        assert!(approval.consume("architect").is_err());
        assert!(approval.consume("product").is_ok());
        assert!(approval.consume("architect").is_err());
        assert_eq!(approval.used, 1);
    }
}
