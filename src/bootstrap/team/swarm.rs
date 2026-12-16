//! Only the coordinator schedules approved calls. Local review never starts a third client.
mod interrogate;
mod request;

use super::{
    Adapter, dispatch,
    evidence::{field, private_record, require},
    project,
    replay::{private, trial},
};
use std::{
    ffi::OsString,
    fs::File,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    thread,
};

struct Job {
    seat: &'static str,
    adapter: &'static Adapter,
    program: PathBuf,
    input: String,
    row: String,
}

enum Completion {
    Synthesis(Job),
    Review(interrogate::Review),
}

struct Panel {
    root: PathBuf,
    jobs: [Job; 2],
    completion: Completion,
    parallel: bool,
    review: String,
    hash: String,
}

struct Outcome {
    started: bool,
    status: &'static str,
    note: Option<String>,
    model: Option<&'static str>,
}

impl Outcome {
    fn stopped(status: &'static str) -> Self {
        Self {
            started: false,
            status,
            note: None,
            model: None,
        }
    }

    fn from_reply(started: bool, reply: io::Result<String>, review: bool) -> Self {
        let validate = if review {
            interrogate::validate
        } else {
            dispatch::approved_note
        };
        let note = reply.as_deref().ok().and_then(validate).map(str::to_owned);
        let status = match (&note, &reply) {
            (Some(_), _) => "ok",
            (None, Ok(text)) if review && text == "REQUEST_CHANGES" => "refused",
            (None, Ok(_)) => "invalid_result",
            _ => trial::client_status(&reply),
        };
        Self {
            started,
            status,
            note,
            model: None,
        }
    }
}

impl Job {
    fn send(&self, notes: &str, review: bool) -> Outcome {
        let mut started = false;
        let input = format!("{}{notes}", self.input);
        let mut model = None;
        let answer = self
            .adapter
            .team_reply(self.program.clone(), &input, None, false, &mut started)
            .and_then(|r| {
                model = field(&r.fields, "model_id")
                    .ok()
                    .and_then(|id| self.adapter.trial_model(id));
                r.answer
            });
        Outcome {
            model,
            ..Outcome::from_reply(started, answer, review)
        }
    }
}

fn schedule(
    parallel: bool,
    send: impl Fn(usize) -> Outcome + Sync,
    combine: impl FnOnce(&str, &str) -> Outcome,
) -> [Outcome; 3] {
    let (a, b) = if parallel {
        // Both belong to the same authorised wave. Always join before deciding on synthesis.
        thread::scope(|scope| {
            let Ok(a) = thread::Builder::new().spawn_scoped(scope, || send(0)) else {
                return (Outcome::stopped("failed"), Outcome::stopped("skipped"));
            };
            let b = send(1);
            let a = a.join().unwrap_or(Outcome {
                started: true,
                status: "failed",
                note: None,
                model: None,
            });
            (a, b)
        })
    } else {
        let a = send(0);
        let b = if a.note.is_some() {
            send(1)
        } else {
            Outcome::stopped("skipped")
        };
        (a, b)
    };
    let synthesis = match (&a.note, &b.note) {
        (Some(a), Some(b)) => combine(a, b),
        _ => Outcome::stopped("skipped"),
    };
    [a, b, synthesis]
}

impl Panel {
    fn seats(&self) -> impl Iterator<Item = &Job> {
        self.jobs.iter().chain(match &self.completion {
            Completion::Synthesis(job) => Some(job),
            Completion::Review(_) => None,
        })
    }

    fn stage(&self) -> &'static str {
        match self.completion {
            Completion::Synthesis(_) => "swarm",
            Completion::Review(_) => "interrogate",
        }
    }

    fn dispatch(&self, args: &[OsString], path: &Path, job: &Job, notes: &str) -> Outcome {
        match self.current(args, path) {
            Ok(()) => job.send(notes, matches!(self.completion, Completion::Review(_))),
            Err(status) => Outcome::stopped(status),
        }
    }

    fn combine(&self, args: &[OsString], path: &Path, a: &str, b: &str) -> Outcome {
        match &self.completion {
            Completion::Synthesis(job) => {
                self.dispatch(args, path, job, &format!("Note a: {a}\nNote b: {b}"))
            }
            Completion::Review(review) => Outcome {
                note: Some(review.merge(a, b)),
                ..Outcome::stopped("local")
            },
        }
    }

    fn current(&self, args: &[OsString], record: &Path) -> Result<(), &'static str> {
        let fresh = request::prepare(args).map_err(|_| "ineligible")?;
        if fresh.hash != self.hash
            || !self
                .root
                .join(".factory")
                .symlink_metadata()
                .is_ok_and(|m| m.is_dir())
            || private_record(record).is_err()
        {
            return Err("ineligible");
        }
        match record.with_extension("cancel").symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            _ => Err("cancelled"),
        }
    }

    fn run(&self, args: &[OsString], hash: &str) -> io::Result<()> {
        require(self.hash == hash, "approval")?;
        let path = project::factory_dir(&self.root)?.join(format!("{}-{hash}.tsv", self.stage()));
        let mut record = private(&path)?;
        writeln!(record, "{}selection_sha256={hash}", self.review)?;
        let results = schedule(
            self.parallel,
            |index| self.dispatch(args, &path, &self.jobs[index], ""),
            |a, b| self.combine(args, &path, a, b),
        );
        self.finish(args, &path, record, results)
    }

    fn account(&self, record: &mut File, results: &[Outcome; 3]) -> io::Result<usize> {
        let mut calls = 0;
        for (job, result) in self.seats().zip(results) {
            let started = usize::from(result.started);
            calls += started;
            write!(
                record,
                "seat={} started={started} status={}",
                job.seat, result.status
            )?;
            if result.started && matches!(self.completion, Completion::Review(_)) {
                write!(
                    record,
                    " provider={} model={}",
                    job.adapter.provider,
                    result.model.unwrap_or("unknown")
                )?;
            }
            writeln!(record)?;
        }
        if matches!(self.completion, Completion::Review(_)) {
            let model = interrogate::diversity(results);
            writeln!(record, "model_diversity={model}")?;
            println!("model_diversity={model}");
        }
        Ok(calls)
    }

    fn finish(
        &self,
        args: &[OsString],
        path: &Path,
        mut record: File,
        results: [Outcome; 3],
    ) -> io::Result<()> {
        let calls = self.account(&mut record, &results)?;
        let complete = match &results[2].note {
            Some(note) => self.save(args, path, note, &mut record).is_ok(),
            None => false,
        };
        let coverage = if complete { "complete" } else { "incomplete" };
        let report = format!("coverage={coverage} calls_started={calls}");
        writeln!(record, "{report}")?;
        println!("{report}");
        require(complete, "incomplete")
    }

    fn save(
        &self,
        args: &[OsString],
        path: &Path,
        note: &str,
        record: &mut File,
    ) -> io::Result<()> {
        if let Err(status) = self.current(args, path) {
            writeln!(record, "summary status={status}")?;
            return Err(io::Error::other(status));
        }
        let body = format!("{note}\n");
        let hash = project::sha256(body.as_bytes())?;
        private(&path.with_extension("txt"))?.write_all(body.as_bytes())?;
        writeln!(record, "summary_sha256={hash}")
    }
}

pub(super) fn optional(args: &[OsString], approval: Option<&str>) -> Option<ExitCode> {
    let stage = args.first()?.to_str()?;
    matches!(stage, "swarm" | "interrogate").then(|| start(stage, args, approval))
}

fn start(stage: &str, args: &[OsString], approval: Option<&str>) -> ExitCode {
    let Ok(panel) = request::prepare(args) else {
        eprintln!("status=incomplete reason=invalid_{stage}");
        return ExitCode::FAILURE;
    };
    if let Some(hash) = approval {
        if panel.run(args, hash).is_err() {
            eprintln!("status=incomplete reason={stage}_stopped");
            return ExitCode::FAILURE;
        }
    } else {
        println!(
            "status=preview\n{}selection_sha256={}",
            panel.review, panel.hash
        );
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swarm_worker_loss_after_dispatch_preserves_the_peer_and_stops_synthesis() {
        let [a, b, summary] = schedule(
            true,
            |index| match index {
                0 => panic!("simulated worker loss after dispatch"),
                1 => Outcome::from_reply(true, Ok("APPROVE\nnote".into()), false),
                _ => panic!("unexpected call"),
            },
            |_, _| panic!("unexpected synthesis"),
        );
        assert!(a.started && b.started && !summary.started);
        assert_eq!(
            [a.status, b.status, summary.status],
            ["failed", "ok", "skipped"]
        );
    }

    #[test]
    fn swarm_timeout_stops_the_queue_and_counts_the_started_request() {
        let [a, b, summary] = schedule(
            false,
            |index| {
                assert_eq!(index, 0);
                Outcome::from_reply(true, Err(io::ErrorKind::TimedOut.into()), false)
            },
            |_, _| panic!("unexpected synthesis"),
        );
        assert!(a.started && !b.started && !summary.started);
        assert_eq!(
            [a.status, b.status, summary.status],
            ["timeout", "skipped", "skipped"]
        );
    }
}
