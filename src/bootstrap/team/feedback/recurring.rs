mod automatic;
mod improve;
pub(in crate::bootstrap::team) use automatic::{Outcome, outcome};
pub(in crate::bootstrap::team) use improve::{Suggestion, Suggestions};

use super::super::{
    board,
    evidence::profile,
    stages::reader::{self, Record},
    stops::{self, Stop},
};
use super::{
    Observation, data, field, labels, open_regular, read_log, read_report, require, select, sha256,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    fs::File,
    io::{self, Error, ErrorKind},
    path::Path,
    process::ExitCode,
    time::SystemTime,
};

struct Note {
    id: String,
    labels: Observation,
    code: Option<&'static str>,
    behavior: String,
    differs: bool,
}

fn note(id: &str, text: &str) -> io::Result<Note> {
    let expected = field(text, "expected")?;
    let observed = field(text, "observed")?;
    let behavior = sha256(format!("{expected}\0{observed}").as_bytes())?;
    let code = stops::reason(observed).map(|r| r.code());
    Ok(Note {
        id: id.into(),
        labels: labels(text)?,
        code,
        behavior,
        differs: expected != observed,
    })
}

fn entry<'a>(line: &'a str, scope: &str) -> io::Result<(&'a str, String)> {
    let (id, body) = line
        .strip_prefix("id=")
        .and_then(|line| line.split_once('\t'))
        .ok_or(Error::other("Observação inválida"))?;
    require(sha256(body.as_bytes())? == id, "Observação alterada")?;
    Ok((id, data(body, scope)?))
}

fn current(log: &str, scope: &str) -> io::Result<Vec<Note>> {
    let mut seen = BTreeSet::new();
    let mut live = BTreeMap::new();
    for line in log.lines() {
        let (id, text) = entry(line, scope)?;
        if !seen.insert(id) {
            continue;
        }
        if let Ok(previous) = field(&text, "supersedes") {
            require(live.remove(previous).is_some(), "Correção inválida")?;
        }
        live.insert(id, text);
    }
    live.into_iter().map(|(id, text)| note(id, &text)).collect()
}

fn open_notes(dir: &Path) -> io::Result<Option<File>> {
    match open_regular(&dir.join("feedback.tsv"), File::options().read(true)) {
        Ok(file) => Ok(Some(file)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn notes(dir: &Path, scope: &str) -> io::Result<Vec<Note>> {
    match open_notes(dir)? {
        Some(file) => current(&read_log(&file, scope)?, scope),
        None => Ok(Vec::new()),
    }
}

struct Trace {
    roles: Vec<&'static str>,
    stop: Option<Stop>,
    satisfied: bool,
}

fn stage(row: &reader::Stage) -> &'static str {
    if row.name == "worker" {
        row.role
    } else {
        row.name
    }
}

fn failure(text: &str, record: &Record) -> Option<Stop> {
    let stage = stage(record.rows.last()?);
    let stop = stops::recorded(text)?;
    (stop.stage == stage && stop.reason.code() == record.stop?.code()).then_some(stop)
}

fn trace(text: &str, record: &Record) -> Option<Trace> {
    let state = field(text, "state").ok()?;
    if record.rows.is_empty() || record.rows.iter().any(|r| r.outcome == "incomplete") {
        return None;
    }
    let stop = match state {
        "failed" => Some(failure(text, record)?),
        _ if record.rows.iter().any(|r| r.outcome == "failed") => return None,
        _ => None,
    };
    Some(Trace {
        roles: record.rows.iter().map(|r| r.role).collect(),
        stop,
        satisfied: state == "already_satisfied",
    })
}

fn control(stop: Stop) -> bool {
    matches!(
        stops::signal(stop.reason.code()),
        "refused" | "changes_requested"
    )
}

fn matches_stop(note: &Note, stop: Stop) -> bool {
    note.labels.category != "useful_result"
        && note.code == Some(stop.reason.code())
        && note.labels.role.as_deref() == Some(stop.stage)
}

impl Trace {
    fn stage(&self, note: &Note) -> Option<&'static str> {
        if self.satisfied {
            return Some("base");
        }
        let role = note.labels.role.as_deref()?;
        self.roles.iter().copied().find(|r| *r == role)
    }

    fn kind(&self, note: &Note, stage: &str, joined: bool) -> &'static str {
        if !joined && note.labels.criterion.is_none() {
            return "unresolved";
        }
        if note.labels.category == "useful_result" {
            return "positive";
        }
        if self.satisfied || self.stop.is_some_and(control) {
            return "challenge";
        }
        let failed = self.stop.is_some_and(|s| s.stage == stage);
        if !joined && (failed || note.code.is_some()) {
            return "unresolved";
        }
        "problem"
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::bootstrap::team) struct Group {
    pub kind: &'static str,
    pub profile: String,
    pub stage: &'static str,
    pub category: String,
    pub criterion: String,
    pub reason: &'static str,
    // Internal comparison only. Never print a note or its text digest.
    distinction: String,
}

struct Attempt {
    run: String,
    profile: String,
    task: String,
    hash: Option<String>,
}

#[derive(Default)]
struct Evidence {
    attempts: BTreeSet<String>,
    tasks: BTreeSet<String>,
    references: BTreeSet<String>,
}

type Groups = BTreeMap<Group, Evidence>;

fn task_key(text: &str, run: &str) -> io::Result<String> {
    let (key, issue) = board::task_key(text, run);
    if text
        .lines()
        .any(|s| s.starts_with("issue=") || s.starts_with("repository="))
    {
        require(
            issue.is_some() && !text.starts_with("task="),
            "Tarefa ambígua",
        )?;
    }
    Ok(key)
}

impl Attempt {
    fn new(run: &str, text: &str, profile: String, hash: Option<String>) -> io::Result<Self> {
        let key = task_key(text, run)?;
        Ok(Self {
            run: run.into(),
            profile,
            task: if hash.is_some() {
                sha256(key.as_bytes())?
            } else {
                key
            },
            hash,
        })
    }

    fn add(&self, groups: &mut Groups, key: Group, id: &str) {
        let reason = key.reason;
        let evidence = groups.entry(key).or_default();
        evidence.attempts.insert(self.run.clone());
        evidence.tasks.insert(self.task.clone());
        if let Some(hash) = &self.hash {
            evidence.references.insert(format!(
                "run={} task={} report_sha256={hash} feedback_id={id} stop={reason}",
                self.run, self.task
            ));
        }
    }

    fn collect(&self, groups: &mut Groups, trace: Option<&Trace>, notes: &[Note]) {
        let stop = trace.and_then(|t| t.stop);
        let joined = stop.filter(|s| notes.iter().filter(|n| matches_stop(n, *s)).count() == 1);
        for note in notes {
            let linked = joined.filter(|s| matches_stop(note, *s));
            let (stage, kind) = status(trace, note, linked.is_some());
            let key = Group {
                profile: self.profile.clone(),
                stage,
                kind,
                category: note.labels.category.clone(),
                criterion: note.labels.criterion.clone().unwrap_or("-".into()),
                reason: linked.map_or("-", |s| s.reason.code()),
                distinction: if kind == "unresolved" {
                    note.id.clone()
                } else {
                    note.behavior.clone()
                },
            };
            self.add(groups, key, &note.id);
        }
        if let Some(stop) = stop.filter(|s| !control(*s) && joined.is_none()) {
            self.add_stop(groups, stop);
        }
    }

    fn add_stop(&self, groups: &mut Groups, stop: Stop) {
        self.add(
            groups,
            Group {
                profile: self.profile.clone(),
                kind: "problem",
                stage: stop.stage,
                category: "stop".into(),
                criterion: "-".into(),
                reason: stop.reason.code(),
                distinction: String::new(),
            },
            "-",
        );
    }
}

fn status(trace: Option<&Trace>, note: &Note, joined: bool) -> (&'static str, &'static str) {
    if let Some(t) = trace
        && let Some(stage) = t.stage(note)
    {
        return (stage, t.kind(note, stage, joined));
    }
    ("-", "unresolved")
}

fn evidence(
    root: &Path,
    run: &str,
    text: &str,
    modified: SystemTime,
) -> io::Result<(String, Option<Trace>)> {
    if automatic::captured(text) {
        let (profile, trace, _) = automatic::verified(root, run, text, modified)?;
        return Ok((profile.into(), Some(trace)));
    }
    let trace = reader::read(root, run).ok().and_then(|r| trace(text, &r));
    Ok((format!("{:?}", profile(text)?), trace))
}

enum View<'a> {
    Recurring,
    Improve,
    Board(&'a mut Groups),
}

fn board_notes(root: &Path, run: &str, text: &str) -> io::Result<Vec<Note>> {
    // A watch refresh needs no report or project hashes without a journal.
    let Some(file) = open_notes(&super::run_dir(root, run)?)? else {
        super::check_report(text)?;
        return Ok(Vec::new());
    };
    let (_, scope, _) = select(root, run, &sha256(text.as_bytes())?)?;
    let log = read_log(&file, &scope)?;
    drop(file); // Let writers proceed while we verify the copied observations.
    current(&log, &scope)
}

fn observations(
    root: &Path,
    run: &str,
    text: &str,
    view: &View<'_>,
) -> io::Result<(Option<String>, Vec<Note>)> {
    if matches!(view, View::Board(_)) {
        return Ok((None, board_notes(root, run, text)?));
    }
    let hash = sha256(text.as_bytes())?;
    let (dir, scope, _) = select(root, run, &hash)?;
    Ok((Some(hash), notes(&dir, &scope)?))
}

fn inspect(
    root: &Path,
    run: &str,
    text: &str,
    modified: SystemTime,
    groups: &mut Groups,
    view: View<'_>,
) -> io::Result<()> {
    let (hash, mut notes) = observations(root, run, text, &view)?;
    let (profile, trace) = evidence(root, run, text, modified)?;
    let attempt = Attempt::new(run, text, profile, hash)?;
    if !matches!(view, View::Recurring) {
        // Learning uses the recurring groups before the stricter proposal checks.
        if let View::Board(recurring) = view {
            attempt.collect(recurring, trace.as_ref(), &notes);
        }
        improve::screen(text, trace.as_ref(), &mut notes)?;
    }
    attempt.collect(groups, trace.as_ref(), &notes);
    Ok(())
}

fn header(group: &Group, evidence: &Evidence) -> String {
    format!(
        "group={} profile={} stage={} category={} criterion={} reason={} attempts={} tasks={}",
        group.kind,
        group.profile,
        group.stage,
        group.category,
        group.criterion,
        group.reason,
        evidence.attempts.len(),
        evidence.tasks.len()
    )
}

fn scan(
    root: &Path,
    mut visit: impl FnMut(&str, &str, SystemTime) -> io::Result<()>,
) -> io::Result<Vec<String>> {
    require(root.symlink_metadata()?.is_dir(), "Projeto inválido")?;
    let mut rows = Vec::new();
    let mut ids = board::ids(root)?;
    ids.sort_unstable();
    for run in ids {
        match read_report(root, &run) {
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Ok((text, modified)) if visit(&run, &text, modified).is_ok() => continue,
            _ => rows.push(format!("unresolved run={run}")),
        }
    }
    Ok(rows)
}

fn summary(root: &Path, action: &str) -> io::Result<(String, ExitCode)> {
    if action == "--automatic" {
        return automatic::summary(root);
    }
    let improve = action == "--improve";
    let mut groups = Groups::new();
    let mut rows = scan(root, |run, text, modified| {
        let view = if improve {
            View::Improve
        } else {
            View::Recurring
        };
        inspect(root, run, text, modified, &mut groups, view)
    })?;
    if improve {
        return improve::report(groups, rows);
    }
    for (group, evidence) in groups {
        rows.push(header(&group, &evidence));
        rows.extend(evidence.references);
    }
    Ok((rows.join("\n"), ExitCode::SUCCESS))
}

pub(super) fn start(project: &OsStr, root: &OsStr, action: &OsStr) -> ExitCode {
    let (Some("--project"), Some(action @ ("--automatic" | "--improve" | "--recurring"))) =
        (project.to_str(), action.to_str())
    else {
        eprintln!("{}", super::USAGE);
        return ExitCode::from(2);
    };
    match summary(Path::new(root).components().as_path(), action) {
        Ok((result, code)) => {
            println!("{result}");
            code
        }
        Err(_) => {
            eprintln!("Histórico local indisponível.");
            ExitCode::FAILURE
        }
    }
}

pub(in crate::bootstrap::team) struct Problem {
    original: Note,
    clean: String,
}

#[derive(Debug, PartialEq)]
pub(in crate::bootstrap::team) enum Finding {
    Repeat(String),
    Clean(String),
    Missing,
}

impl Problem {
    pub(in crate::bootstrap::team) fn labels(&self) -> (&str, &str) {
        let labels = &self.original.labels;
        (labels.criterion.as_deref().unwrap(), &labels.category)
    }

    pub(in crate::bootstrap::team) fn read(
        root: &Path,
        run: &str,
        hash: &str,
        id: &str,
    ) -> io::Result<Self> {
        let (dir, scope, _) = select(root, run, hash)?;
        let text = data(&super::observation_body(&dir, &scope, id)?, &scope)?;
        Self::from_text(id, &text)
    }

    fn from_text(id: &str, text: &str) -> io::Result<Self> {
        let original = note(id, text)?;
        require(
            original.labels.role.as_deref() == Some("qa")
                && original.labels.criterion.is_some()
                && original.labels.category != "useful_result",
            "Observação de QA inválida",
        )?;
        require(original.differs, "Falha sem diferença")?;
        let expected = field(text, "expected")?;
        let clean = sha256(format!("{expected}\0{expected}").as_bytes())?;
        Ok(Self { original, clean })
    }

    fn classify(&self, n: Note) -> Option<Finding> {
        let a = &self.original;
        if n.labels.role != a.labels.role || n.labels.criterion != a.labels.criterion {
            return None;
        }
        if n.behavior == a.behavior && n.labels.category == a.labels.category {
            return Some(Finding::Repeat(n.id));
        }
        if n.labels.category == "useful_result" && n.behavior == self.clean {
            return Some(Finding::Clean(n.id));
        }
        None
    }

    pub(in crate::bootstrap::team) fn check(
        &self,
        root: &Path,
        run: &str,
        report: &str,
    ) -> io::Result<Finding> {
        let (dir, scope, _) = select(root, run, &sha256(report.as_bytes())?)?;
        let mut findings = notes(&dir, &scope)?
            .into_iter()
            .filter_map(|n| self.classify(n));
        Ok(match (findings.next(), findings.next()) {
            (Some(one), None) => one,
            _ => Finding::Missing,
        })
    }
}

#[cfg(test)]
mod follow_up_tests {
    use super::*;
    const RAW: &str =
        "role=qa\ncriterion=CA-01\ncategory=missed_requirement\nexpected=Deadline\nobserved=Late";
    #[test]
    fn only_a_current_matching_observation_can_mark_a_check() {
        let problem = Problem::from_text("source", RAW).unwrap();
        let classify = |s: &str| problem.classify(note("id", s).unwrap());
        assert_eq!(classify(RAW), Some(Finding::Repeat("id".into())));
        let clear = RAW
            .replace("missed_requirement", "useful_result")
            .replace("Late", "Deadline");
        assert_eq!(classify(&clear), Some(Finding::Clean("id".into())));
        for input in [
            RAW.replace("role=qa", "role=engineer"),
            RAW.replace("criterion=CA-01\n", ""),
            RAW.replace("Late", "Deadline"),
            RAW.replace("missed_requirement", "useful_result"),
        ] {
            assert!(Problem::from_text("source", &input).is_err());
            assert_eq!(classify(&input), None);
        }
        for input in [
            RAW.replace("Late", "Different"),
            RAW.replace("missed_requirement", "unnecessary_step"),
            clear.replace("Deadline", "Different"),
            clear.replace("CA-01", "CA-02"),
        ] {
            assert_eq!(classify(&input), None);
        }
    }
}
