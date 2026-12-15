use super::super::{
    delivery,
    evidence::{field, profile, run_dir, validate_id},
    github, roles,
};
use crate::bootstrap::{Task, agent_ids, pilot_test_count};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::Path,
    time::SystemTime,
};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum State {
    Pending,
    Running,
    Unknown,
    Failed,
    Review,
    Done,
}

pub(super) struct Attempt {
    pub review: Option<super::decision::Review>,
    pub id: String,
    pub issue: Option<i32>,
    pub state: State,
    pub profile: &'static str,
    pub roles: Vec<&'static str>,
    pub adapter: Option<&'static str>,
    pub base: Option<usize>,
    pub candidate: Option<usize>,
    pub acceptance: Option<bool>,
    pub elapsed: Option<u64>,
    modified: SystemTime,
}

fn open_report(root: &Path, id: &str, name: &str) -> io::Result<(fs::File, SystemTime)> {
    let path = run_dir(root, id)?.join(name);
    let info = path.symlink_metadata()?;
    if !info.is_file() || info.nlink() != 1 {
        return Err(io::Error::other("Invalid report"));
    }
    let file = fs::File::open(path)?;
    let opened = file.metadata()?;
    if (opened.dev(), opened.ino()) != (info.dev(), info.ino()) {
        return Err(io::Error::other("Report changed"));
    }
    Ok((file, opened.modified()?))
}

pub(super) fn read(root: &Path, id: &str, name: &str) -> io::Result<(String, SystemTime)> {
    let (file, modified) = open_report(root, id, name)?;
    let mut text = String::new();
    file.take(65537).read_to_string(&mut text)?;
    if text.len() > 65536 {
        return Err(io::Error::other("Oversized report"));
    }
    Ok((text, modified))
}

fn has(text: &str, prefix: &str) -> bool {
    text.lines().any(|line| line.starts_with(prefix))
}

fn known_profile(text: &str) -> &'static str {
    if has(text, "task=") {
        let tasks = [Task::Version.name(), Task::RegisterClaude.name()];
        return match field(text, "task") {
            Ok(task) if tasks.contains(&task) && !has(text, "profile=") => "Rust",
            _ => "—",
        };
    }
    match profile(text) {
        Ok(super::super::Profile::Rust) => "Rust",
        Ok(super::super::Profile::Node) => "Node",
        Err(_) => "—",
    }
}

fn history(text: &str) -> Option<Vec<&'static str>> {
    if has(text, "attempt=") {
        return (has(text, "task=")
            && !has(text, "dispatch=")
            && matches!(field(text, "attempt"), Ok("1"))
            && adapter(text, "agent").is_some())
        .then(|| vec!["agent"]);
    }
    text.lines()
        .filter_map(|line| line.strip_prefix("dispatch="))
        .map(|id| roles::ROLES.iter().find(|r| r.id == id).map(|r| r.id))
        .collect()
}

fn adapter(text: &str, role: &str) -> Option<&'static str> {
    let identity = field(text, role).ok()?;
    let name = if role == "agent" {
        identity
    } else {
        identity.split_ascii_whitespace().nth(1)?
    };
    agent_ids().find(|id| *id == name)
}

fn task_key(text: &str, id: &str) -> (String, Option<i32>) {
    if let (Ok(repo), Ok(number)) = (field(text, "repository"), field(text, "issue"))
        && let Some(n) = github::number(number)
        && let Some(repo) = github::slug(repo)
    {
        return (format!("{}#{n}", repo.to_ascii_lowercase()), Some(n));
    }
    (id.into(), None)
}

pub(super) fn digest(text: &str, key: &str) -> bool {
    field(text, key).is_ok_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn reviewable(text: &str) -> bool {
    if !digest(text, "candidate_sha256") || !digest(text, "patch_sha256") {
        return false;
    }
    if !has(text, "task=") {
        return delivery::gates(text).is_ok();
    }
    let counts = count(text, "base_passed").zip(count(text, "candidate_passed"));
    has(text, "attempt=")
        && digest(text, "base_sha256")
        && matches!(field(text, "base_satisfied"), Ok("false"))
        && matches!(field(text, "candidate_satisfied"), Ok("true"))
        && counts.is_some_and(|(base, candidate)| pilot_test_count(base, candidate))
}

fn proposal(text: &str) -> bool {
    has(text, "candidate_") || has(text, "review=") || has(text, "patch_sha256=")
}

fn base_result(text: &str) -> Option<bool> {
    count(text, "base_passed")?;
    field(text, "base_satisfied").ok()?.parse().ok()
}

fn awaiting_base(text: &str) -> bool {
    !has(text, "base_passed=") && !has(text, "base_satisfied=") && digest(text, "base_sha256")
}

fn valid_candidate(text: &str) -> bool {
    count(text, "candidate_passed").is_some()
        && matches!(field(text, "candidate_satisfied"), Ok("true" | "false"))
}

fn unfinished(text: &str, modified: SystemTime, started: bool) -> State {
    if has(text, "elapsed_ms=") || !modified.elapsed().is_ok_and(|age| age.as_secs() < 300) {
        return State::Unknown;
    }
    let needs_work = base_result(text) == Some(false);
    match (started, proposal(text)) {
        (false, false) if needs_work || awaiting_base(text) => State::Pending,
        (true, false) if needs_work => State::Running,
        (true, true) if needs_work && valid_candidate(text) => State::Running,
        _ => State::Unknown,
    }
}

fn status(text: &str, modified: SystemTime, profile: &str, roles: Option<&[&str]>) -> State {
    let Some(roles) = roles else {
        return State::Unknown;
    };
    if profile == "—" || !text.ends_with('\n') {
        return State::Unknown;
    }
    for line in text.lines() {
        let Some((key, _)) = line.split_once('=') else {
            return State::Unknown;
        };
        if let Some(role) = key.strip_suffix("_decision")
            && !roles.contains(&role)
        {
            return State::Unknown;
        }
    }
    let started = !roles.is_empty();
    if !has(text, "state=") {
        return unfinished(text, modified, started);
    }
    final_state(text, started)
}

fn final_state(text: &str, started: bool) -> State {
    if !text
        .lines()
        .next_back()
        .is_some_and(|last| last.starts_with("state="))
    {
        return State::Unknown;
    }
    match field(text, "state") {
        Ok("failed") => State::Failed,
        Ok("review_required") if reviewable(text) => State::Review,
        Ok("already_satisfied")
            if !started && !proposal(text) && base_result(text) == Some(true) =>
        {
            State::Done
        }
        _ => State::Unknown,
    }
}

fn count(text: &str, key: &str) -> Option<usize> {
    field(text, key).ok()?.parse().ok().filter(|n| *n > 0)
}

pub(super) fn pending(root: &Path, id: &str) -> io::Result<String> {
    let (text, modified) = read(root, id, "report.txt")?;
    let state = status(
        &text,
        modified,
        known_profile(&text),
        history(&text).as_deref(),
    );
    if state != State::Review {
        return Err(io::Error::other("A proposta não aguarda revisão"));
    }
    Ok(text)
}

fn attempt(root: &Path, id: &str) -> (String, Attempt) {
    let (text, modified) =
        read(root, id, "report.txt").unwrap_or_else(|_| (String::new(), SystemTime::UNIX_EPOCH));
    let (key, issue) = task_key(&text, id);
    let roles = history(&text);
    let profile = known_profile(&text);
    let state = status(&text, modified, profile, roles.as_deref());
    let roles = roles.unwrap_or_default();
    let candidate = count(&text, "candidate_passed");
    let check = if candidate.is_some() {
        "candidate_satisfied"
    } else {
        "base_satisfied"
    };
    let review = match state {
        State::Review => super::decision::review(root, id, &text),
        _ => None,
    };
    let item = Attempt {
        review,
        id: id.into(),
        issue,
        modified,
        state,
        profile,
        adapter: roles.last().and_then(|id| adapter(&text, id)),
        roles,
        base: count(&text, "base_passed"),
        candidate,
        acceptance: field(&text, check).ok().and_then(|v| v.parse().ok()),
        elapsed: field(&text, "elapsed_ms").ok().and_then(|v| v.parse().ok()),
    };
    (key, item)
}

fn ids(root: &Path) -> io::Result<Vec<String>> {
    let dir = root.join(".factory");
    if !dir.symlink_metadata()?.is_dir() {
        return Err(io::Error::other("Invalid directory"));
    }
    let mut ids = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if validate_id(&name).is_ok() && entry.file_type()?.is_dir() {
            ids.push(name);
        }
    }
    Ok(ids)
}

pub(super) fn tasks(root: &Path, filter: Option<&str>) -> Vec<Vec<Attempt>> {
    if !super::project_dir(root) {
        return Vec::new();
    }
    let ids = match filter {
        Some(id) => vec![id.to_owned()],
        None => ids(root).unwrap_or_default(),
    };
    let mut groups = BTreeMap::<String, Vec<Attempt>>::new();
    for id in ids {
        let (key, run) = attempt(root, &id);
        groups.entry(key).or_default().push(run);
    }
    let mut tasks: Vec<_> = groups.into_values().collect();
    for runs in &mut tasks {
        runs.sort_by(|a, b| b.modified.cmp(&a.modified).then(b.id.cmp(&a.id)));
    }
    tasks.sort_by(|a, b| b[0].modified.cmp(&a[0].modified));
    tasks
}
