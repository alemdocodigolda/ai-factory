mod agent;
mod barrier;
mod catalogue;
mod change;
mod process;
mod project;
mod registration;
mod registry;
mod review;
pub mod roles;
mod task;
mod team;
mod validate;

use agent::Adapter;
use project::Files;
use registry::AGENTS;
use std::{
    ffi::OsString,
    fs,
    io::{self, Error, Write},
    path::Path,
    process::ExitCode,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use task::Task;
pub use team::board::board;
pub use team::discover::discover;
pub use team::eligibility::{eligible, recommend};
pub use team::feedback;
pub use team::local_task;
pub use team::plan::plan;
pub use team::setup;
use team::stops;
pub use team::stops::explain;
use validate::ResultSet;

pub fn approval(command: &str, args: &[OsString]) -> ExitCode {
    match command {
        "chain" => team::chain::start(args),
        "align" => team::discover::align::start(args),
        "guidance" => team::replay::guidance::start(args),
        "decide" => team::board::decide(args),
        "deliver" => team::delivery::deliver(args),
        _ => ExitCode::from(2),
    }
}

pub fn agent_ids() -> impl Iterator<Item = &'static str> {
    AGENTS.iter().map(|adapter| adapter.id)
}

pub fn agents() -> ExitCode {
    for adapter in AGENTS {
        let state = if adapter.path().is_some() {
            "disponível"
        } else {
            "ausente"
        };
        println!("{}: {state} ({})", adapter.id, adapter.provider);
    }
    ExitCode::SUCCESS
}

struct Job<'a> {
    goal: &'a str,
    task: Task,
    adapter: &'static Adapter,
}

pub fn start(command: &str, args: Vec<OsString>) -> ExitCode {
    if command == "select" {
        return team::selection::select(&args);
    }
    if command == "preview" {
        return team::preview::preview(&args);
    }
    if command == "compare" {
        return compare(&args);
    }
    if command == "trial" {
        return team::replay::trial::start(&args);
    }
    if command == "evaluate" {
        return match args.first().and_then(|a| a.to_str()) {
            Some("process") => team::replay::process::start(&args),
            _ => team::replay::evaluate_attempt(&args),
        };
    }
    if command == "replay" {
        return team::replay::start(&args);
    }
    run_command(args)
}

fn compare(args: &[OsString]) -> ExitCode {
    if args.first().is_some_and(|s| s == "--project") {
        team::board::efficiency::start(args)
    } else {
        team::replay::compare::start(args)
    }
}

fn run_command(args: Vec<OsString>) -> ExitCode {
    if args
        .get(2)
        .is_some_and(|arg| arg == "--team" || arg == "--preset")
    {
        return team::start(args);
    }
    let [project, path, agent, id, goal] = args.as_slice() else {
        return ExitCode::from(2);
    };
    if project != "--project" || agent != "--agent" {
        return ExitCode::from(2);
    }
    let Some(adapter) = AGENTS.iter().find(|a| id == a.id) else {
        eprintln!("Identificador de agente desconhecido.");
        return ExitCode::from(2);
    };
    let goal = goal.to_str().unwrap_or_default();
    let Some(task) = Task::from_goal(goal) else {
        eprintln!("Objetivo não suportado ou ambíguo.");
        return ExitCode::from(2);
    };
    match run(
        Path::new(path),
        Job {
            goal,
            task,
            adapter,
        },
        Adapter::propose,
        validate::check,
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Execução interrompida. {e}");
            ExitCode::FAILURE
        }
    }
}

type Propose = fn(&Adapter, &str) -> io::Result<String>;
type Check = fn(&Path, Task) -> io::Result<ResultSet>;

fn run(root: &Path, job: Job, propose: Propose, check: Check) -> io::Result<()> {
    let base = project::snapshot(root)?;
    let dir = project::create_run(root)?;
    println!("Execução: {}", dir.display());
    let mut report = fs::File::create_new(dir.join("report.txt"))?;
    writeln!(
        report,
        "task={}\nagent={}\nprovider={}\nbase_sha256={}",
        job.task.name(),
        job.adapter.id,
        job.adapter.provider,
        project::digest(&base)?
    )?;
    let started = Instant::now();
    let result =
        pilot(&dir, &base, job, &mut report, propose, check).and_then(
            |candidate| match candidate {
                Some(files) => review::finish(root, &dir, &base, &files, &mut report)
                    .map(|_| "review_required"),
                None => Ok("already_satisfied"),
            },
        );
    if let Err(error) = &result {
        stops::record_pilot(&mut report, error)?;
    }
    outcome(&mut report, started, result)
}

fn utc_ms() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis()
        .try_into()
        .ok()
}

fn outcome(report: &mut fs::File, started: Instant, result: io::Result<&str>) -> io::Result<()> {
    let (state, signal) = match &result {
        Ok(state) => (*state, *state),
        Err(error) => ("failed", stops::failure_signal(error)),
    };
    if state == "review_required"
        && let Some(ms) = utc_ms()
    {
        writeln!(report, "proposal_ready_utc_ms={ms}")?;
    }
    writeln!(report, "elapsed_ms={}", started.elapsed().as_millis())?;
    writeln!(report, "automatic_feedback={signal}\nstate={state}")?;
    println!("{}", result?);
    Ok(())
}

fn pilot(
    dir: &Path,
    base: &Files,
    job: Job,
    report: &mut fs::File,
    propose: Propose,
    check: Check,
) -> io::Result<Option<Files>> {
    let stage = |label, files: &Files, report: &mut fs::File| {
        assess(
            dir,
            label,
            files,
            report,
            |path| check(path, job.task).map_err(|e| stops::pilot_error(label, e)),
            project::snapshot,
        )
    };
    let before = stage("base", base, report)?;
    if before.satisfied {
        return Ok(None);
    }
    writeln!(report, "attempt=1")?;
    let answer = propose(job.adapter, &job.task.prompt(job.goal, base))?;
    let files = job.task.candidate(base, &answer)?;
    let after = stage("candidate", &files, report)?;
    if !after.satisfied || !pilot_test_count(before.passed, after.passed) {
        return Err(stops::failed_checks("candidate"));
    }
    Ok(Some(files))
}

fn pilot_test_count(base: usize, candidate: usize) -> bool {
    base.checked_add(1) == Some(candidate)
}

#[cfg(test)]
mod tests;

fn assess(
    dir: &Path,
    stage: &str,
    files: &Files,
    report: &mut fs::File,
    check: impl FnOnce(&Path) -> io::Result<ResultSet>,
    snapshot: impl FnOnce(&Path) -> io::Result<Files>,
) -> io::Result<ResultSet> {
    let source = dir.join(stage);
    project::save(&source, files)?;
    let result = check(&source)?;
    if snapshot(&source)? != *files {
        return Err(Error::other("Cópia alterada durante os testes"));
    }
    writeln!(
        report,
        "{stage}_passed={}\n{stage}_satisfied={}",
        result.passed, result.satisfied
    )?;
    Ok(result)
}
