use super::{attempt::Attempt, guidance, outcome, process, project};
use crate::bootstrap::team::{
    evidence::{field, valid_digest},
    stages::reader,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    io,
    path::Path,
    process::ExitCode,
};

mod input;
mod metrics;
pub(in crate::bootstrap::team) mod models;
mod revisions;
mod skills;
pub(super) use revisions::assess;
pub(in crate::bootstrap::team) use skills::reflect;

type Result<T> = std::result::Result<T, &'static str>;

// The reader pins the case, input, checks and collaborators to the catalogue.
// A comparison only needs the matching key, the one variable and observations.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    case: String,
    version: u16,
    repetition: u32,
    environment: String,
}

#[derive(PartialEq)]
struct Worker {
    digest: String,
    adapter: String,
    provider: String,
    model: Option<&'static str>,
}

struct Trial {
    skill: Option<String>,
    input: Option<String>,
    started: Option<u64>,
    reason: &'static str,
    id: String,
    outcome: &'static str,
    process: &'static str,
    failed: bool,
    timeout: bool,
    elapsed: Option<u64>,
    usage: metrics::Usage,
}

impl Trial {
    fn counterpart<'a>(&self, key: &Key, rows: &'a Rows) -> Option<&'a Trial> {
        rows.get(key).filter(|other| self.input == other.input)
    }

    fn verified(&self) -> bool {
        self.outcome == "pass" && self.process == "pass"
    }

    fn detail(&self) -> String {
        let state = if self.timeout {
            "timeout"
        } else if self.failed {
            "failed"
        } else {
            "complete"
        };
        format!("{}/{}/{}/{state}", self.id, self.outcome, self.process)
    }
}

type Rows = BTreeMap<Key, Trial>;

fn compare(role: &str, left: &Path, right: &Path, skill: Option<&str>) -> Result<bool> {
    let mut ids = BTreeSet::new();
    let (a, wa, source) = input::read(left, "left", role, &mut ids)?;
    let (b, wb, other) = input::read(right, "right", role, &mut ids)?;
    if source != other {
        return Err("mixed_origin");
    }
    if let Some(id) = skill {
        skills::check(role, id, &a, &b, &wa, &wb)?;
    } else if a.values().chain(b.values()).any(|t| t.skill.is_some()) {
        return Err("undeclared_skill");
    } else if wa.digest == wb.digest {
        return Err("same_worker");
    }
    println!("role={role}\norigin={source}_declared\nhuman_acceptance=not_assessed");
    paired(&a, &b, &wa, &wb)
}

fn paired(a: &Rows, b: &Rows, wa: &Worker, wb: &Worker) -> Result<bool> {
    let mut pairs = Vec::new();
    for (key, t) in a {
        if let Some(other) = t.counterpart(key, b) {
            pairs.push((key, t, other));
        } else {
            unmatched("left", key, t);
        }
    }
    for (key, t) in b {
        if t.counterpart(key, a).is_none() {
            unmatched("right", key, t);
        }
    }
    if pairs.is_empty() {
        return Err("unmatched");
    }
    metrics::summary(wa, wb, &pairs);
    Ok(pairs.len() == a.len() && pairs.len() == b.len())
}

fn unmatched(side: &str, key: &Key, trial: &Trial) {
    println!(
        "unmatched={side} case={} version={} repetition={} attempt={}",
        key.case,
        key.version,
        key.repetition,
        trial.detail()
    );
}

pub(in crate::bootstrap) fn start(args: &[OsString]) -> ExitCode {
    let [flag, role, l, left, r, right, tail @ ..] = args else {
        return ExitCode::from(2);
    };
    if (l.to_str(), r.to_str()) != (Some("--left"), Some("--right")) {
        return ExitCode::from(2);
    }
    let (left, right) = (Path::new(left), Path::new(right));
    let role = match (flag.to_str(), role.to_str(), tail) {
        (Some("--guidance"), _, []) => {
            return revisions::start(Path::new(role), left, right, false);
        }
        (Some("--guidance"), _, [track]) if track == "--track" => {
            return revisions::start(Path::new(role), left, right, true);
        }
        (Some("--role"), Some(name @ ("reviewer" | "engineer" | "qa")), _) => name,
        _ => return ExitCode::from(2),
    };
    by_role(role, left, right, tail)
}

fn by_role(role: &str, left: &Path, right: &Path, tail: &[OsString]) -> ExitCode {
    let skill = match tail {
        [] => None,
        [option, id] if option == "--skill" => Some(id.to_str().unwrap_or_default()),
        _ => return ExitCode::from(2),
    };
    match compare(role, left, right, skill) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(reason) => {
            let status = if skill.is_some() || reason == "undeclared_skill" {
                "inconclusive"
            } else {
                "invalid"
            };
            println!("comparison={status}\nreason={reason}");
            ExitCode::FAILURE
        }
    }
}
