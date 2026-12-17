mod cases;
mod history;
pub(super) use history::verify_plan;
pub(super) mod recurring;
pub(super) use cases::qualified;

use super::{
    evidence::{bounded, field, open_regular, read_report, require, run_dir, valid_digest},
    project::sha256,
    roles::ROLES,
};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::File,
    io::{self, Error, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::ExitCode,
};

pub const USAGE: &str = "factory feedback --project <dir> --run <id> --report <report-sha256> --input <path>\nfactory feedback --project <dir> --run <id> --report <report-sha256> --history <feedback-id>\nfactory feedback --project <dir> --follow-up <plan> --pairs <path>\nfactory feedback --project <dir> --automatic\nfactory feedback --project <dir> --recurring\nfactory feedback --project <dir> --improve\nfactory feedback --project <dir> --run <id> --report <report-sha256> --review <feedback-id> (--match <origin> | --link <case> <version> <review-sha256> | --decline | --draft <name> [--accept <input-sha256> <review-sha256>] | --qualify <case-or-draft> [--execute <approval-sha256> | --reuse <attempt-id>])";
const MAX_LOG: u64 = 1_048_576;

pub fn start(args: &[OsString]) -> ExitCode {
    if let [project, root, action] = args {
        return recurring::start(project, root, action);
    }
    if let [project, root, flag, plan, pairs, path] = args
        && flag == "--follow-up"
    {
        if project != "--project" || pairs != "--pairs" {
            return ExitCode::from(2);
        }
        return super::board::efficiency::follow_up::start(
            Path::new(root),
            Path::new(plan),
            Path::new(path),
        );
    }
    for_run(args)
}

fn for_run(args: &[OsString]) -> ExitCode {
    let [
        project,
        root,
        run,
        name,
        report,
        digest,
        action,
        param,
        tail @ ..,
    ] = args
    else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    if [project, run, report].map(|s| s.to_str().unwrap_or_default())
        != ["--project", "--run", "--report"]
        || !matches!(
            (action.to_str(), tail),
            (Some("--input" | "--history"), []) | (Some("--review"), [_, ..])
        )
    {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let id = name.to_str().unwrap_or_default();
    let hash = digest.to_str().unwrap_or_default();
    let root = Path::new(root).components().as_path();
    let result = select(root, id, hash).and_then(|(dir, scope, report)| {
        if action == "--history" {
            let feedback = param.to_str().unwrap_or_default();
            let note = observation(&dir, &scope, feedback)?;
            return history::summary(root, id, &report, hash, feedback, &note);
        }
        if action == "--review" {
            return cases::review(&dir, &scope, param.to_str().unwrap_or_default(), tail);
        }
        let text = read_input(&dir, Path::new(param))?;
        save(&dir, &scope, &text).map(|id| format!("feedback_id={id}"))
    });
    respond(result, tail)
}

fn respond(result: io::Result<String>, tail: &[OsString]) -> ExitCode {
    match result {
        Ok(entry) => {
            println!("{entry}");
            ExitCode::SUCCESS
        }
        Err(_) if tail.first().is_some_and(|action| action == "--qualify") => {
            eprintln!("outcome=inconclusive\nprocess=inconclusive\nqualified=false");
            ExitCode::FAILURE
        }
        Err(_) => {
            eprintln!("Feedback recusado. Confirme a execução, o relatório e a observação.");
            ExitCode::FAILURE
        }
    }
}

fn description(value: &str) -> bool {
    value.len() <= 1000 && !value.trim().is_empty() && !value.chars().any(char::is_control)
}

pub(super) fn valid(key: &str, value: &str) -> bool {
    match key {
        "category" => matches!(
            value,
            "missed_requirement" | "unnecessary_step" | "useful_result"
        ),
        "expected" | "observed" => description(value),
        "role" => ROLES.iter().any(|r| r.id == value),
        "criterion" => value.strip_prefix("CA-").is_some_and(|id| {
            (2..=6).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
        }),
        "supersedes" => valid_digest(value),
        _ => false,
    }
}

fn parse(text: &str) -> io::Result<(String, Option<&str>)> {
    let mut fields = BTreeMap::new();
    for line in text.lines() {
        let (key, value) = line.split_once('=').ok_or(Error::other("Campo inválido"))?;
        require(valid(key, value), "Campo inválido")?;
        require(fields.insert(key, value).is_none(), "Campo repetido")?;
    }
    for key in ["category", "expected", "observed"] {
        require(fields.contains_key(key), "Campo em falta")?;
    }
    let previous = fields.get("supersedes").copied();
    let data = fields
        .into_iter()
        .map(|(k, v)| format!("\t{k}={v}"))
        .collect();
    Ok((data, previous))
}

fn read_input(dir: &Path, path: &Path) -> io::Result<String> {
    let parent = path.parent().ok_or(Error::other("Ficheiro inválido"))?;
    require(
        parent.canonicalize()? == dir.canonicalize()?,
        "Execução diferente",
    )?;
    let file = open_regular(path, File::options().read(true))?;
    bounded(&file, 4096)
}

fn check_report(report: &str) -> io::Result<()> {
    require(valid_digest(field(report, "base_sha256")?), "Base em falta")?;
    let state = field(report, "state")?;
    require(
        matches!(state, "failed" | "review_required" | "already_satisfied"),
        "Estado inválido",
    )?;
    require(
        report.ends_with(&format!("state={state}\n")),
        "Relatório incompleto",
    )
}

pub(super) fn journal(path: &Path, create: bool) -> io::Result<File> {
    let mut options = File::options();
    options.read(true).append(true).mode(0o600);
    if !create {
        return open_regular(path, &options);
    }
    let file = match options.create_new(true).open(path) {
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
            open_regular(path, options.create_new(false))?
        }
        result => result?,
    };
    Ok(file)
}

fn require_private(file: &File) -> io::Result<()> {
    require(file.metadata()?.mode() & 0o077 == 0, "Registo não privado")
}

fn read_log(file: &File, scope: &str) -> io::Result<String> {
    require_private(file)?;
    file.try_lock_shared()?;
    locked_log(file, scope)
}

fn locked_log(file: &File, scope: &str) -> io::Result<String> {
    let log = bounded(file, MAX_LOG)?;
    let prefix = format!("{scope}\t");
    for line in log.split_inclusive('\n') {
        let (_, body) = line
            .split_once('\t')
            .ok_or(Error::other("Registo inválido"))?;
        require(
            body.starts_with(&prefix) && body.ends_with('\n'),
            "Registo inválido",
        )?;
    }
    Ok(log)
}

fn check_previous<'a>(log: &'a str, previous: &str) -> io::Result<&'a str> {
    let prefix = format!("id={previous}\t");
    let body = log
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .ok_or(Error::other("Observação em falta"))?;
    require(sha256(body.as_bytes())? == previous, "Observação inválida")?;
    let correction = format!("\tsupersedes={previous}");
    require(
        !log.lines().any(|line| line.ends_with(&correction)),
        "Observação substituída",
    )?;
    Ok(body)
}

pub(super) struct Observation {
    pub category: String,
    pub role: Option<String>,
    pub criterion: Option<String>,
}

fn observation_body(dir: &Path, scope: &str, id: &str) -> io::Result<String> {
    let file = open_regular(&dir.join("feedback.tsv"), File::options().read(true))?;
    let log = read_log(&file, scope)?;
    check_previous(&log, id).map(str::to_owned)
}

pub(super) fn observation(dir: &Path, scope: &str, id: &str) -> io::Result<Observation> {
    let body = observation_body(dir, scope, id)?;
    labels(&data(&body, scope)?)
}

fn data(body: &str, scope: &str) -> io::Result<String> {
    let data = body
        .strip_prefix(&format!("{scope}\t"))
        .ok_or(Error::other("Observação inválida"))?
        .replace('\t', "\n");
    parse(&data)?;
    Ok(data)
}

fn labels(data: &str) -> io::Result<Observation> {
    Ok(Observation {
        category: field(data, "category")?.into(),
        role: field(data, "role").ok().map(str::to_owned),
        criterion: field(data, "criterion").ok().map(str::to_owned),
    })
}

fn append(path: &Path, scope: &str, line: &str, previous: Option<&str>) -> io::Result<()> {
    let mut file = journal(path, previous.is_none())?;
    require_private(&file)?;
    file.lock()?;
    let log = locked_log(&file, scope)?;
    if log.split_inclusive('\n').any(|entry| entry == line) {
        return Ok(());
    }
    require((log.len() + line.len()) as u64 <= MAX_LOG, "Registo cheio")?;
    if let Some(previous) = previous {
        check_previous(&log, previous)?;
    }
    file.write_all(line.as_bytes())
}

fn save(dir: &Path, scope: &str, text: &str) -> io::Result<String> {
    let (data, previous) = parse(text)?;
    let body = format!("{scope}{data}");
    let id = sha256(body.as_bytes())?;
    let line = format!("id={id}\t{body}\n");
    append(&dir.join("feedback.tsv"), scope, &line, previous)?;
    Ok(id)
}

fn verified_report(root: &Path, run: &str, hash: &str) -> io::Result<String> {
    let (report, _) = read_report(root, run)?;
    require(sha256(report.as_bytes())? == hash, "O relatório mudou")?;
    check_report(&report)?;
    Ok(report)
}

pub(super) fn select(root: &Path, run: &str, hash: &str) -> io::Result<(PathBuf, String, String)> {
    require(root.symlink_metadata()?.is_dir(), "Projeto inválido")?;
    let dir = run_dir(root, run)?;
    let project = sha256(root.canonicalize()?.as_os_str().as_encoded_bytes())?;
    let scope =
        format!("project_sha256={project}\trun={run}\treport_sha256={hash}\tstatus=pending_review");
    let report = verified_report(root, run, hash)?;
    Ok((dir, scope, report))
}

#[cfg(test)]
pub(super) fn simulated_feedback(dir: &Path, scope: &str, data: &str) -> String {
    save(dir, scope, data).unwrap()
}
