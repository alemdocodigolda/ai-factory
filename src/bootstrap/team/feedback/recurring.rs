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
};

struct Note {
    id: String,
    labels: Observation,
    code: Option<&'static str>,
    behavior: String,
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

fn notes(dir: &Path, scope: &str) -> io::Result<Vec<Note>> {
    match open_regular(&dir.join("feedback.tsv"), File::options().read(true)) {
        Ok(file) => current(&read_log(&file, scope)?, scope),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

struct Trace {
    record: Record,
    stop: Option<Stop>,
    satisfied: bool,
}

fn failure(text: &str, record: &Record) -> Option<Stop> {
    let last = record.rows.last()?;
    let stage = if last.name == "worker" {
        last.role
    } else {
        last.name
    };
    let stop = stops::recorded(text)?;
    (stop.stage == stage && stop.reason.code() == record.stop?.code()).then_some(stop)
}

fn trace(text: &str, record: Record) -> Option<Trace> {
    let state = field(text, "state").ok()?;
    if record.rows.is_empty() || record.rows.iter().any(|r| r.outcome == "incomplete") {
        return None;
    }
    let stop = match state {
        "failed" => Some(failure(text, &record)?),
        _ if record.rows.iter().any(|r| r.outcome == "failed") => return None,
        _ => None,
    };
    Some(Trace {
        record,
        stop,
        satisfied: state == "already_satisfied",
    })
}

fn control(stop: Stop) -> bool {
    matches!(
        stop.reason.code(),
        "scope_refused" | "approval_refused" | "review_refused"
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
        self.record
            .rows
            .iter()
            .find(|r| r.role == role)
            .map(|r| r.role)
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
struct Group {
    kind: &'static str,
    profile: String,
    stage: &'static str,
    category: String,
    criterion: String,
    reason: &'static str,
    // Internal comparison only. Never print a note or its text digest.
    distinction: String,
}

struct Attempt {
    run: String,
    profile: String,
    task: String,
    hash: String,
}

#[derive(Default)]
struct Evidence {
    attempts: BTreeSet<String>,
    tasks: BTreeSet<String>,
    references: BTreeSet<String>,
}

type Groups = BTreeMap<Group, Evidence>;

impl Attempt {
    fn add(&self, groups: &mut Groups, key: Group, id: &str) {
        let reference = format!(
            "run={} task={} report_sha256={} feedback_id={id} stop={}",
            self.run, self.task, self.hash, key.reason
        );
        let evidence = groups.entry(key).or_default();
        evidence.attempts.insert(self.run.clone());
        evidence.tasks.insert(self.task.clone());
        evidence.references.insert(reference);
    }

    fn collect(&self, groups: &mut Groups, trace: Option<Trace>, notes: Vec<Note>) {
        let stop = trace.as_ref().and_then(|t| t.stop);
        let joined = stop.filter(|s| notes.iter().filter(|n| matches_stop(n, *s)).count() == 1);
        for note in notes {
            let linked = joined.filter(|s| matches_stop(&note, *s));
            let (stage, kind) = status(trace.as_ref(), &note, linked.is_some());
            let key = Group {
                profile: self.profile.clone(),
                stage,
                kind,
                category: note.labels.category,
                criterion: note.labels.criterion.unwrap_or("-".into()),
                reason: linked.map_or("-", |s| s.reason.code()),
                distinction: if kind == "unresolved" {
                    note.id.clone()
                } else {
                    note.behavior
                },
            };
            self.add(groups, key, &note.id);
        }
        if let Some(stop) = stop.filter(|s| !control(*s) && joined.is_none()) {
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
}

fn status(trace: Option<&Trace>, note: &Note, joined: bool) -> (&'static str, &'static str) {
    if let Some(t) = trace
        && let Some(stage) = t.stage(note)
    {
        return (stage, t.kind(note, stage, joined));
    }
    ("-", "unresolved")
}

fn inspect(root: &Path, run: &str, groups: &mut Groups) -> io::Result<()> {
    let (text, _) = read_report(root, run)?;
    let hash = sha256(text.as_bytes())?;
    let (dir, scope, text) = select(root, run, &hash)?;
    let profile = format!("{:?}", profile(&text)?);
    let (task_id, _) = board::task_key(&text, run);
    let task = sha256(task_id.as_bytes())?;
    let trace = reader::read(root, run).ok().and_then(|r| trace(&text, r));
    let notes = notes(&dir, &scope)?;
    let attempt = Attempt {
        run: run.into(),
        profile,
        task,
        hash,
    };
    attempt.collect(groups, trace, notes);
    Ok(())
}

fn render(groups: Groups, rows: &mut Vec<String>) {
    for (group, evidence) in groups {
        rows.push(format!(
            "group={} profile={} stage={} category={} criterion={} reason={} attempts={} tasks={}",
            group.kind,
            group.profile,
            group.stage,
            group.category,
            group.criterion,
            group.reason,
            evidence.attempts.len(),
            evidence.tasks.len()
        ));
        rows.extend(evidence.references);
    }
}

fn summary(root: &Path) -> io::Result<String> {
    require(root.symlink_metadata()?.is_dir(), "Projeto inválido")?;
    let mut groups = Groups::new();
    let mut rows = Vec::new();
    let mut ids = board::ids(root)?;
    ids.sort_unstable();
    for run in ids {
        if let Err(e) = inspect(root, &run, &mut groups)
            && e.kind() != ErrorKind::NotFound
        {
            rows.push(format!("unresolved run={run}"));
        }
    }
    render(groups, &mut rows);
    Ok(rows.join("\n"))
}

pub(super) fn start(project: &OsStr, root: &OsStr, action: &OsStr) -> ExitCode {
    if project != "--project" || action != "--recurring" {
        eprintln!("{}", super::USAGE);
        return ExitCode::from(2);
    }
    match summary(Path::new(root).components().as_path()) {
        Ok(result) => {
            println!("{result}");
            ExitCode::SUCCESS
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
        let expected = field(text, "expected")?;
        let clean = sha256(format!("{expected}\0{expected}").as_bytes())?;
        require(original.behavior != clean, "Falha sem diferença")?;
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
