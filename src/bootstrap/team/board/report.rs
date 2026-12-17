use super::super::{
    delivery,
    evidence::{field, profile, read_report, valid_digest, validate_id},
    feedback::recurring::{self, Outcome},
    github, quality, roles,
};
use crate::bootstrap::{Task, agent_ids, pilot_test_count};
use std::{collections::BTreeMap, fs, io, path::Path, time::SystemTime};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum State {
    Pending,
    Running,
    Unknown,
    Failed,
    Review,
    Done,
}

pub(super) enum Quality {
    Measured(quality::Summary),
    Missing,
    Unsupported,
    Unavailable,
}

fn checks(text: &str, profile: &str) -> Quality {
    match (profile, field(text, "quality")) {
        ("Node", Ok("unsupported")) => Quality::Unsupported,
        ("Rust", Ok("unavailable")) => Quality::Unavailable,
        ("Rust", Ok(_)) => quality::bound(text).map_or(Quality::Missing, Quality::Measured),
        _ => Quality::Missing,
    }
}

#[derive(Clone, Copy)]
pub(super) enum Acceptance {
    Base(bool),
    Proposal(bool),
}

pub(super) struct Attempt {
    pub title: Option<String>,
    pub missing_security: bool,
    pub key: String,
    pub outcome: Option<Outcome>,
    pub quality: Quality,
    pub review: Option<super::decision::Review>,
    pub orphaned_decision: bool,
    pub id: String,
    pub issue: Option<i32>,
    pub state: State,
    pub profile: &'static str,
    pub roles: Vec<&'static str>,
    pub adapter: Option<&'static str>,
    pub base: Option<usize>,
    pub candidate: Option<usize>,
    pub acceptance: Option<Acceptance>,
    pub elapsed: Option<u64>,
    pub start: Option<(u64, u64)>,
    modified: SystemTime,
}

impl Attempt {
    pub(super) fn order(&self) -> (Option<(u64, u64)>, SystemTime, &str) {
        (self.start, self.modified, &self.id)
    }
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

pub(super) fn issue_key(repo: &str, number: &str) -> Option<(String, i32)> {
    let n = github::number(number)?;
    let repo = github::slug(repo)?;
    Some((format!("{}#{n}", repo.to_ascii_lowercase()), n))
}

pub(in super::super) fn task_key(text: &str, id: &str) -> (String, Option<i32>) {
    if let (Ok(repo), Ok(number)) = (field(text, "repository"), field(text, "issue"))
        && let Some((key, n)) = issue_key(repo, number)
    {
        return (key, Some(n));
    }
    (id.into(), None)
}

pub(super) fn digest(text: &str, key: &str) -> bool {
    field(text, key).is_ok_and(valid_digest)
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

pub(in super::super) fn completed_profile(
    text: &str,
    modified: SystemTime,
) -> io::Result<&'static str> {
    let profile = known_profile(text);
    let state = status(text, modified, profile, history(text).as_deref());
    if matches!(state, State::Failed | State::Review | State::Done) && digest(text, "base_sha256") {
        return Ok(profile);
    }
    Err(io::Error::other("Execução incompleta"))
}

pub(in super::super) fn pilot_check_failed(text: &str, stage: &str) -> bool {
    match stage {
        "base" => awaiting_base(text) && !has(text, "attempt=") && !proposal(text),
        "candidate" => {
            has(text, "attempt=") && base_result(text) == Some(false) && failed_candidate(text)
        }
        _ => false,
    }
}

fn failed_candidate(text: &str) -> bool {
    if !proposal(text) {
        return true;
    }
    let counts = count(text, "base_passed").zip(count(text, "candidate_passed"));
    valid_candidate(text)
        && (matches!(field(text, "candidate_satisfied"), Ok("false"))
            || counts.is_some_and(|(base, candidate)| !pilot_test_count(base, candidate)))
}

fn count(text: &str, key: &str) -> Option<usize> {
    field(text, key).ok()?.parse().ok().filter(|n| *n > 0)
}

pub(super) fn pending(root: &Path, id: &str) -> io::Result<String> {
    let (text, modified) = read_report(root, id)?;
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

fn missing_security(text: &str, state: State, roles: &[&str]) -> bool {
    state == State::Failed
        && roles.is_empty()
        && field(text, "security_required").ok() == Some("true")
        && field(text, "security_status").ok() == Some("missing_worker")
}

fn attempt(root: &Path, id: &str, metrics: &mut super::metrics::Summary) -> Attempt {
    let report = read_report(root, id);
    let missing = matches!(&report, Err(e) if e.kind() == io::ErrorKind::NotFound);
    let (text, modified) = report.unwrap_or_else(|_| (String::new(), SystemTime::UNIX_EPOCH));
    if !missing && let Some(progress) = &mut metrics.progress {
        progress.observe(root, id, &text, modified);
    }
    let (key, issue) = task_key(&text, id);
    let roles = history(&text);
    let profile = known_profile(&text);
    let state = status(&text, modified, profile, roles.as_deref());
    metrics.run(root, id, state, &text);
    let roles = roles.unwrap_or_default();
    let candidate = count(&text, "candidate_passed");
    let acceptance = match (state, candidate) {
        (State::Unknown, _) => None,
        (_, Some(_)) => field(&text, "candidate_satisfied")
            .ok()
            .and_then(|v| v.parse().ok())
            .map(Acceptance::Proposal),
        (_, None) => base_result(&text).map(Acceptance::Base),
    };
    let outcome = recurring::outcome(root, id, &text, modified).ok();
    let review = match state {
        State::Review => {
            super::decision::review(root, id, &text, outcome.as_ref().map(|o| o.human))
        }
        _ => None,
    };
    Attempt {
        key,
        title: None,
        missing_security: missing_security(&text, state, &roles),
        outcome,
        quality: checks(&text, profile),
        orphaned_decision: super::decision::orphaned(root, id, review.as_ref()),
        review,
        id: id.into(),
        issue,
        start: None,
        modified,
        state,
        profile,
        adapter: roles.last().and_then(|id| adapter(&text, id)),
        roles,
        base: count(&text, "base_passed"),
        candidate,
        acceptance,
        elapsed: field(&text, "elapsed_ms").ok().and_then(|v| v.parse().ok()),
    }
}

pub(in super::super) fn ids(root: &Path) -> io::Result<Vec<String>> {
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

#[derive(Default)]
pub(super) struct Board {
    pub comparison: Option<super::efficiency::follow_up::Comparison>,
    pub roles: super::efficiency::follow_up::RolePairs,
    pub tasks: Vec<Vec<Attempt>>,
    pub gates: BTreeMap<String, super::inbox::Gate>,
    pub queued: BTreeMap<String, super::queue::Entry>,
}

pub(super) fn tasks(
    root: &Path,
    filter: Option<&str>,
    metrics: &mut super::metrics::Summary,
) -> Board {
    if !super::project_dir(root) {
        return Board::default();
    }
    let ids = match filter {
        Some(id) => vec![id.to_owned()],
        None => {
            metrics.progress = Some(Default::default());
            ids(root).unwrap_or_default()
        }
    };
    let mut groups = BTreeMap::<String, Vec<Attempt>>::new();
    for id in ids {
        if filter.is_none() && metrics.preparation(root, &id) {
            continue;
        }
        let run = attempt(root, &id, metrics);
        groups.entry(run.key.clone()).or_default().push(run);
    }
    let starts = metrics.history.order();
    if filter.is_none() {
        metrics.history.preparation_names(root);
    }
    let mut queue = super::queue::read(root).unwrap_or_default();
    metrics.history.add_plans(&mut queue);
    let mut board = assemble(groups, &starts, queue, filter.is_none());
    metrics.history.pending(root, &mut board);
    if filter.is_none() {
        board.comparison = super::efficiency::follow_up::Comparison::read(root);
        board.roles = super::efficiency::follow_up::RolePairs::read(root, &metrics.history);
        metrics.history.outcomes(root, &board);
    }
    board
}

fn assemble(
    groups: BTreeMap<String, Vec<Attempt>>,
    starts: &BTreeMap<String, (u64, u64)>,
    mut queue: BTreeMap<String, super::queue::Entry>,
    include_waiting: bool,
) -> Board {
    let mut board = Board::default();
    for (key, mut runs) in groups {
        for run in runs.iter_mut() {
            run.start = starts.get(&run.id).copied();
        }
        runs.sort_by(|a, b| b.order().cmp(&a.order()));
        runs[0].title = queue.remove(&key).and_then(|entry| entry.title);
        board.tasks.push(runs);
    }
    board.tasks.sort_by(|a, b| b[0].order().cmp(&a[0].order()));
    if include_waiting {
        board.queued = queue;
    }
    board
}
