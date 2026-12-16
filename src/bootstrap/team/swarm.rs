//! Explicit three-call exception. The coordinator alone schedules clients.
mod arena;
mod request;

use super::{
    Adapter, dispatch,
    evidence::{private_record, require},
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

struct Swarm {
    root: PathBuf,
    jobs: [Job; 3],
    parallel: bool,
    review: String,
    hash: String,
}

struct Outcome {
    started: bool,
    status: &'static str,
    note: Option<String>,
}

impl Outcome {
    fn stopped(status: &'static str) -> Self {
        Self {
            started: false,
            status,
            note: None,
        }
    }

    fn from_reply(started: bool, reply: io::Result<String>) -> Self {
        let note = reply
            .as_deref()
            .ok()
            .and_then(dispatch::approved_note)
            .map(str::to_owned);
        let status = match (&note, &reply) {
            (Some(_), _) => "ok",
            (None, Ok(_)) => "invalid_result",
            _ => trial::client_status(&reply),
        };
        Self {
            started,
            status,
            note,
        }
    }
}

impl Job {
    fn invoke(&self, notes: &str, started: &mut bool) -> io::Result<String> {
        let input = format!("{}{notes}", self.input);
        self.adapter
            .team_reply(self.program.clone(), &input, None, false, started)
            .and_then(|r| r.answer)
    }

    fn send(&self, notes: &str) -> Outcome {
        let mut started = false;
        let answer = self.invoke(notes, &mut started);
        Outcome::from_reply(started, answer)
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

fn current(root: &Path, record: &Path, same: bool) -> Result<(), &'static str> {
    if !same
        || !root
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

impl Swarm {
    fn current(&self, args: &[OsString], record: &Path) -> Result<(), &'static str> {
        current(
            &self.root,
            record,
            request::prepare(args).is_ok_and(|fresh| fresh.hash == self.hash),
        )
    }

    fn run(&self, args: &[OsString], hash: &str) -> io::Result<()> {
        require(self.hash == hash, "approval")?;
        let path = project::factory_dir(&self.root)?.join(format!("swarm-{hash}.tsv"));
        let mut record = private(&path)?;
        writeln!(record, "{}selection_sha256={hash}", self.review)?;
        let send = |index: usize, notes: &str| match self.current(args, &path) {
            Ok(()) => self.jobs[index].send(notes),
            Err(status) => Outcome::stopped(status),
        };
        let results = schedule(
            self.parallel,
            |index| send(index, ""),
            |a, b| send(2, &format!("Note a: {a}\nNote b: {b}")),
        );
        self.finish(args, &path, record, results)
    }

    fn finish(
        &self,
        args: &[OsString],
        path: &Path,
        mut record: File,
        results: [Outcome; 3],
    ) -> io::Result<()> {
        let mut calls = 0;
        for (job, result) in self.jobs.iter().zip(&results) {
            let started = usize::from(result.started);
            calls += started;
            writeln!(
                record,
                "seat={} started={started} status={}",
                job.seat, result.status
            )?;
        }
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
    let (stage, rest) = args.split_first()?;
    match stage.to_str()? {
        "arena" => Some(arena::start(rest, approval)),
        "swarm" => Some(start(rest, approval)),
        _ => None,
    }
}

fn start(args: &[OsString], approval: Option<&str>) -> ExitCode {
    let Ok(swarm) = request::prepare(args) else {
        eprintln!("status=incomplete reason=invalid_swarm");
        return ExitCode::FAILURE;
    };
    if let Some(hash) = approval {
        if swarm.run(args, hash).is_err() {
            eprintln!("status=incomplete reason=swarm_stopped");
            return ExitCode::FAILURE;
        }
    } else {
        println!(
            "status=preview\n{}selection_sha256={}",
            swarm.review, swarm.hash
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
                1 => Outcome::from_reply(true, Ok("APPROVE\nnote".into())),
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
                Outcome::from_reply(true, Err(io::ErrorKind::TimedOut.into()))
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
