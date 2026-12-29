use super::super::{super::evidence::assembled, history};
use super::*;

const INVALID: &str = "Feedback automático inconsistente";

pub(super) fn captured(text: &str) -> bool {
    text.lines().any(|s| s.starts_with("automatic_feedback="))
}

fn signal(text: &str, stop: Option<Stop>) -> io::Result<&'static str> {
    let state = field(text, "state")?;
    let expected = match state {
        "failed" => stop.map_or("failed", |s| stops::signal(s.reason.code())),
        "already_satisfied" => "already_satisfied",
        "review_required" => "review_required",
        _ => return Err(Error::other(INVALID)),
    };
    if captured(text) {
        field(text, "automatic_feedback")?; // Reject duplicate labels as well.
        require(
            text.ends_with(&format!("automatic_feedback={expected}\nstate={state}\n")),
            INVALID,
        )?;
    }
    Ok(expected)
}

fn has_stop(text: &str) -> bool {
    text.lines().any(|s| s.starts_with("stop_"))
}

fn pilot(text: &str) -> io::Result<Trace> {
    let state = field(text, "state")?;
    let stop = if has_stop(text) {
        let stop = stops::recorded(text).ok_or(Error::other(INVALID))?;
        require(
            state == "failed"
                && stop.reason.code() == "checks_failed"
                && board::pilot_check_failed(text, stop.stage),
            INVALID,
        )?;
        Some(stop)
    } else {
        None
    };
    Ok(Trace {
        roles: Vec::new(),
        stop,
        satisfied: state == "already_satisfied",
    })
}

// Each dispatch has one stage. Candidate checks follow a successful engineer,
// including when a later gate (e.g. release after review) refuses the result.
fn sequence<'a>(text: &'a str, trace: &Trace) -> Vec<(&'a str, &'static str)> {
    let mut expected = vec![("base", "ok")];
    if trace.satisfied {
        expected.extend([("workers", "skipped"), ("candidate", "skipped")]);
        return expected;
    }
    if assembled(text) && !trace.stop.is_some_and(|s| s.stage == "base") {
        expected.push(("candidate", "ok"));
    }
    for role in text.lines().filter_map(|s| s.strip_prefix("dispatch=")) {
        expected.push((role, "ok"));
        if role == "engineer" && !trace.stop.is_some_and(|s| s.stage == "engineer") {
            expected.push(("candidate", "ok"));
        }
    }
    if trace.stop.is_some() {
        expected.last_mut().unwrap().1 = "failed";
    }
    expected
}

fn valid_stage(stop: Stop) -> bool {
    match stop.reason.code() {
        "checks_failed" => matches!(stop.stage, "base" | "candidate"),
        "review_refused" => stop.stage == "reviewer",
        _ => true,
    }
}

fn team(text: &str, record: Record) -> io::Result<Trace> {
    let trace = trace(text, &record).ok_or(Error::other(INVALID))?;
    require(has_stop(text) == trace.stop.is_some(), INVALID)?;
    require(trace.stop.is_none_or(valid_stage), INVALID)?;
    let actual = record.rows.iter().map(|r| (stage(r), r.outcome));
    require(actual.eq(sequence(text, &trace)), INVALID)?;
    Ok(trace)
}

pub(super) fn verified(
    root: &Path,
    run: &str,
    text: &str,
    modified: SystemTime,
) -> io::Result<(&'static str, Trace, &'static str)> {
    let profile = board::completed_profile(text, modified)?;
    let trace = if text.starts_with("task=") {
        pilot(text)?
    } else {
        team(text, reader::read(root, run)?)?
    };
    let signal = signal(text, trace.stop)?;
    Ok((profile, trace, signal))
}

pub(in crate::bootstrap::team) struct Outcome {
    pub signal: &'static str,
    pub human: &'static str,
    task: String,
    profile: &'static str,
    stop: Option<Stop>,
}

pub(in crate::bootstrap::team) fn outcome(
    root: &Path,
    run: &str,
    text: &str,
    modified: SystemTime,
) -> io::Result<Outcome> {
    let (profile, trace, signal) = verified(root, run, text, modified)?;
    let human = history::human(root, run, text);
    require(human != "stale", INVALID)?;
    Ok(Outcome {
        signal,
        human,
        task: task_key(text, run)?,
        profile,
        stop: trace.stop,
    })
}

fn row(root: &Path, run: &str, text: &str, modified: SystemTime) -> io::Result<(String, String)> {
    let Outcome {
        signal,
        human,
        task,
        profile,
        stop,
    } = outcome(root, run, text, modified)?;
    let (stage, reason) = stop.map_or(("-", "-"), |s| (s.stage, s.reason.code()));
    let task = sha256(task.as_bytes())?;
    let mut row = format!(
        "run={run} task={task} profile={profile} signal={signal} stage={stage} reason={reason} human={human}"
    );
    if let Some(fields) = history::local_fields(text) {
        row.push(' ');
        row.push_str(&fields.join(" "));
    }
    Ok((task, row))
}

pub(super) fn summary(root: &Path) -> io::Result<(String, ExitCode)> {
    let mut tasks = BTreeSet::new();
    let mut rows = Vec::new();
    let missing = scan(root, |run, text, modified| {
        let (key, line) = row(root, run, text, modified)?;
        tasks.insert(key);
        rows.push(line);
        Ok(())
    })?;
    let (label, code) = if missing.is_empty() {
        ("complete", ExitCode::SUCCESS)
    } else {
        ("incomplete", ExitCode::FAILURE)
    };
    let attempts = rows.len();
    let tasks = tasks.len();
    let header = format!(
        "automatic={label} attempts={attempts} tasks={tasks} extra_attempts={} unresolved={}",
        attempts - tasks,
        missing.len()
    );
    rows.insert(0, header);
    rows.extend(missing);
    Ok((rows.join("\n"), code))
}
