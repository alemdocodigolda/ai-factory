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
    if let [stage, rest @ ..] = options
        && stage == "swarm"
    {
        return super::swarm::start(rest, Some(hash));
    }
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
    let pending = super::stages::skills::planned(s.job.members());
    let outcome = execute(s.root, s.job, approval);
    record::finish(&mut file, s.root, &outcome)?;
    let _ = super::stages::skills::finish(s.root, hash, pending);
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
        Job::Run(mut run, plan, protected) => run.start(plan, protected, Some(approval)),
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
pub(super) mod tests {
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

    pub(in crate::bootstrap::team) fn plan_selection(root: &Path) -> Selection<'_> {
        use crate::bootstrap::team::{Profile, roles, scope};
        let inputs = plan::Inputs {
            profile: Profile::Node,
            base: Default::default(),
            issue: github::parse("a/b\nmain\nabc\n1\nTest", "a/b", "abc", 1).unwrap(),
        };
        let mut members = scope::team(&roles::template("full").unwrap()).unwrap();
        members.truncate(2);
        let workers = members
            .iter()
            .map(|m| Assignment {
                role: m.role.id,
                model: None,
                identity: "a".repeat(64),
            })
            .collect();
        Selection {
            root,
            stage: "plan",
            job: Job::Plan(inputs, members),
            workers,
            max_calls: 2,
            context_sha256: "b".repeat(64),
            selection_sha256: "c".repeat(64),
            guidance: None,
        }
    }

    #[test]
    fn incomplete_headers_or_assignments_cannot_start_a_selection() {
        let root = Temp::new().unwrap();
        let selection = plan_selection(&root.path);
        let mut receipt = Vec::new();
        record::start(&mut receipt, &selection).unwrap();
        let text = std::str::from_utf8(&receipt).unwrap();
        assert_eq!(text.matches("assignment=").count(), 2);
        for size in [0, text.rfind("assignment=").unwrap()] {
            let mut short = vec![0; size];
            let error = record::start(&mut short.as_mut_slice(), &selection).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::WriteZero);
            assert_eq!(short, &receipt[..size]);
        }
    }

    #[test]
    fn dispatch_requires_a_writable_receipt_even_with_a_matching_client() {
        use crate::bootstrap::{Adapter, team::scope};
        let root = Temp::new().unwrap();
        let mut member = scope::team("engineer dev codex\nreviewer rev claude")
            .unwrap()
            .remove(0);
        member.adapter = &Adapter {
            id: "/usr/bin/true",
            provider: "local",
            args: &[],
        };
        let path = member.adapter.path().unwrap();
        let identity = trial::identity(member.adapter, Some(&path), None).unwrap();
        let receipt = root.path.join("receipt");
        let attempt = |record| Approval {
            record,
            workers: vec![Assignment {
                role: member.role.id,
                model: None,
                identity: identity.clone(),
            }],
            limit: 1,
            used: 0,
        };
        let mut writable = attempt(File::create(&receipt).unwrap());
        writable.authorize(&member).unwrap();
        let sent = std::fs::read_to_string(&receipt).unwrap();
        assert!(sent.starts_with("dispatch=engineer\tdev\t"));
        let mut readonly = attempt(File::open(&receipt).unwrap());
        assert!(readonly.authorize(&member).is_err());
        assert_eq!(readonly.used, 1);
        assert_eq!(std::fs::read_to_string(receipt).unwrap(), sent);
    }

    #[test]
    fn malformed_or_unknown_traces_cannot_complete_a_receipt() {
        let root = Temp::new().unwrap();
        for (trace, reason) in [
            ("v1\tqa\tfactory.0123456789", "Tentativa inválida"),
            ("v1\tunknown\tfactory.0123456789\t-", "Etapa inválida"),
        ] {
            let path = root.path.join("receipt");
            let original = format!("trace={trace}\n");
            std::fs::write(&path, &original).unwrap();
            let mut file = File::options().read(true).write(true).open(&path).unwrap();
            let error = record::finish(&mut file, &root.path, &Ok(())).unwrap_err();
            assert_eq!(error.to_string(), reason);
            assert_eq!(std::fs::read_to_string(path).unwrap(), original);
        }
    }
}
