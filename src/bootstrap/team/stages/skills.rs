//! One private summary per attempt. Selection and stage formats stay unchanged.
use super::super::{
    eligibility,
    evidence::{field, private_record, require, run_dir, selection_record, validate_id},
};
use super::{Member, Trace, reader};
use crate::bootstrap::{
    AGENTS,
    skills::{self, VERSION},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fs::File,
    io::{self, Error, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    process::ExitCode,
};

const UNKNOWN: &str = "skills=unknown";

impl Member {
    pub(in crate::bootstrap::team) fn note_skill(
        &mut self,
        id: &str,
        digest: &str,
        reason: &'static str,
    ) {
        self.skill_rows
            .push(format!("{id}\t{VERSION}\t{digest}\t{reason}"));
    }
}

fn hash(text: &str) -> io::Result<String> {
    skills::sha256(text).map_err(Error::other)
}

fn save_record(dir: &Path, id: &str, body: &str, proof: &str) -> io::Result<()> {
    let digest = hash(&format!("{body}\0{proof}"))?;
    let mut file = File::options()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(dir.join(format!("skills-{id}.tsv")))?;
    writeln!(file, "{body}sha256={digest}")
}

fn sealed(dir: &Path, id: &str, proof: &str) -> io::Result<String> {
    let text = private_record(&dir.join(format!("skills-{id}.tsv")))?;
    let (body, digest) = text.rsplit_once("sha256=").ok_or(Error::other(UNKNOWN))?;
    require(
        digest == format!("{}\n", hash(&format!("{body}\0{proof}"))?),
        UNKNOWN,
    )?;
    Ok(body.into())
}

fn state(outcome: Option<&str>, sent: bool) -> io::Result<&'static str> {
    match (outcome, sent) {
        (None, false) => Ok("planned,skipped"),
        (Some("failed"), false) => Ok("planned,failed"),
        (Some("failed"), true) => Ok("planned,sent,failed"),
        (Some("ok"), true) => Ok("planned,sent,verified"),
        _ => Err(Error::other(UNKNOWN)),
    }
}

fn rows<'a>(
    members: impl IntoIterator<Item = &'a Member>,
    steps: &[reader::Stage],
    calls: &BTreeMap<&str, bool>,
) -> io::Result<String> {
    let mut text = String::new();
    for m in members {
        let role = m.role.id;
        let target = eligibility::destination(m.adapter).ok_or(Error::other(UNKNOWN))?;
        let sent = calls.get(role).copied().unwrap_or_default();
        let outcome = steps
            .iter()
            .find(|row| row.role == role)
            .map(|row| row.outcome);
        let status = state(outcome, sent)?;
        text.push_str(&format!(
            "{role}\t{target}\t{status}\t{}\t{}\n",
            u8::from(sent),
            m.skill_rows.join("\t")
        ));
    }
    Ok(text)
}

pub(in crate::bootstrap::team) fn planned(team: &[Member]) -> io::Result<String> {
    rows(team, &[], &BTreeMap::new())
}

// A trace already has its own rows. Seal the entire final receipt separately
// so later checks need no access to prompts, answers or mutable output files.
pub(in crate::bootstrap::team) fn finish(
    root: &Path,
    key: &str,
    pending: io::Result<String>,
) -> io::Result<()> {
    let selection = selection_record(root, key)?;
    let rows = if selection.lines().any(|s| s.starts_with("trace=")) {
        String::new()
    } else {
        pending?
    };
    save_record(&root.join(".factory"), key, &rows, &selection)
}

struct Attempt {
    header: String,
    stage: String,
    steps: reader::Record,
    trace: String,
    usage: String,
}

impl Attempt {
    fn open(dir: &Path, id: &str, qa: bool) -> io::Result<Self> {
        let file = if qa {
            format!("qa-{id}.tsv")
        } else {
            "stages-v1.tsv".into()
        };
        let trace = private_record(&dir.join(file))?;
        let usage = private_record(&dir.join(format!("usage-{id}.tsv")))?;
        let header = trace
            .lines()
            .next()
            .ok_or(Error::other(UNKNOWN))?
            .to_owned();
        let stage = header
            .split('\t')
            .nth(1)
            .ok_or(Error::other(UNKNOWN))?
            .to_owned();
        let steps = reader::parse(&trace, &stage, id)?;
        require(usage.lines().next() == Some(&header), UNKNOWN)?;
        require((stage == "qa") == qa, UNKNOWN)?;
        Ok(Self {
            header,
            stage,
            steps,
            trace,
            usage,
        })
    }

    fn proof(&self) -> String {
        format!("{}\0{}", self.trace, self.usage)
    }

    fn report(&self, dir: &Path, id: &str) -> io::Result<String> {
        let data = sealed(dir, id, &self.proof())?;
        let body = data
            .strip_prefix(&format!("{}\n", self.header))
            .ok_or(Error::other(UNKNOWN))?;
        render(&self.stage, id, body, &self.steps.rows)
    }
}

pub(super) fn save<'a>(
    trace: &Trace,
    members: impl IntoIterator<Item = &'a Member>,
) -> io::Result<()> {
    let dir = &trace.directory;
    let id = trace
        .header
        .split('\t')
        .nth(2)
        .ok_or(Error::other(UNKNOWN))?;
    for folder in [dir, dir.parent().ok_or(Error::other(UNKNOWN))?] {
        require(folder.symlink_metadata()?.is_dir(), UNKNOWN)?;
    }
    let attempt = Attempt::open(dir, id, trace.header.starts_with("v1\tqa\t"))?;
    require(attempt.header == trace.header, UNKNOWN)?;
    let rows = rows(members, &attempt.steps.rows, &trace.calls)?;
    save_record(
        dir,
        id,
        &format!("{}\n{rows}", trace.header),
        &attempt.proof(),
    )
}

fn choices(role: &str, values: &[&str]) -> io::Result<String> {
    if values == [""] {
        return Ok(" skill=-".into());
    }
    let mut text = String::new();
    for fields in values.chunks(4) {
        let [id, version, sha, reason] = fields else {
            return Err(Error::other(UNKNOWN));
        };
        require(
            *version == VERSION && matches!(*reason, "explicit" | "default" | "task"),
            UNKNOWN,
        )?;
        let digest = skills::effective(role, id).map_err(Error::other)?.digest;
        require(*sha == digest, UNKNOWN)?;
        text.push_str(&format!(
            " skill={id} version={version} sha256={sha} reason={reason}"
        ));
    }
    Ok(text)
}

fn validate_worker(
    target: &str,
    status: &str,
    calls: &str,
    step: Option<&reader::Stage>,
) -> io::Result<()> {
    let adapter = AGENTS
        .iter()
        .find(|a| eligibility::destination(a) == Some(target))
        .ok_or(Error::other(UNKNOWN))?;
    require(step.is_none_or(|s| s.adapter == adapter.id), UNKNOWN)?;
    let sent = match calls {
        "0" => false,
        "1" => true,
        _ => return Err(Error::other(UNKNOWN)),
    };
    require(status == state(step.map(|s| s.outcome), sent)?, UNKNOWN)
}

fn render(stage: &str, id: &str, body: &str, steps: &[reader::Stage]) -> io::Result<String> {
    let mut out = format!("stage={stage} attempt={id}\n");
    let mut seen = BTreeSet::new();
    for row in body.lines() {
        let values = row.split('\t').collect::<Vec<_>>();
        let [role, target, status, calls, skills @ ..] = values.as_slice() else {
            return Err(Error::other(UNKNOWN));
        };
        require(
            seen.insert(*role) && eligibility::scope(stage, role).is_some(),
            UNKNOWN,
        )?;
        let step = steps.iter().find(|s| s.role == *role);
        validate_worker(target, status, calls, step)?;
        let items = choices(role, skills)?;
        out.push_str(&format!(
            "role={role} destination={target} status={status} calls={calls}{items}\n"
        ));
    }
    require(!seen.is_empty(), UNKNOWN)?;
    Ok(out)
}

fn attempt(root: &Path, id: &str, plan: Option<&str>, header: Option<&str>) -> io::Result<String> {
    require(root.symlink_metadata()?.is_dir(), UNKNOWN)?;
    validate_id(id)?;
    let dir = run_dir(root, plan.unwrap_or(id))?;
    let log = Attempt::open(&dir, id, plan.is_some())?;
    if let Some(plan) = plan {
        require(log.steps.plan.as_deref() == Some(plan), UNKNOWN)?;
    }
    require(header.is_none_or(|h| h == log.header), UNKNOWN)?;
    log.report(&dir, id)
}

pub(in crate::bootstrap::team) fn sent(
    root: &Path,
    run: &str,
    role: &str,
    skill: &str,
) -> io::Result<()> {
    // Reuse the same validated, catalogue-bound evidence as the local reader.
    let text = attempt(root, run, None, None)?;
    let target = format!("role={role} ");
    let item = format!(" skill={skill} version={VERSION} ");
    require(
        text.lines().any(|row| {
            row.starts_with(&target) && row.contains(" calls=1 ") && row.contains(&item)
        }),
        UNKNOWN,
    )
}

fn selected(root: &Path, key: &str) -> io::Result<String> {
    let text = selection_record(root, key)?;
    let rows = sealed(&root.join(".factory"), key, &text)?;
    require(field(&text, "selection_sha256")? == key, UNKNOWN)?;
    let phase = field(&text, "stage")?;
    if !rows.is_empty() {
        return render(phase, key, &rows, &[]);
    }
    let header = field(&text, "trace")?;
    let parts = header.split('\t').collect::<Vec<_>>();
    let ["v1", stage, id, plan] = parts.as_slice() else {
        return Err(Error::other(UNKNOWN));
    };
    require(*stage == phase, UNKNOWN)?;
    attempt(root, id, (phase == "qa").then_some(*plan), Some(header))
}

pub fn show(args: &[OsString]) -> ExitCode {
    let [project, dir, flag, key, tail @ ..] = args else {
        return ExitCode::from(2);
    };
    if project != "--project" {
        return ExitCode::from(2);
    }
    let root = Path::new(dir).components().as_path();
    let id = key.to_str().unwrap_or_default();
    let display = match (flag.to_str(), tail) {
        (Some("--attempt"), []) => attempt(root, id, None, None),
        (Some("--attempt"), [p, plan]) if p == "--plan" => {
            attempt(root, id, Some(plan.to_str().unwrap_or_default()), None)
        }
        (Some("--selection"), []) => selected(root, id),
        _ => return ExitCode::from(2),
    };
    match display {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(_) => {
            println!("{UNKNOWN}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bootstrap::{
        process::{self, Temp},
        project,
        team::scope,
    };
    use std::{process::Command, time::Duration};

    #[test]
    fn skills_require_complete_known_rows_even_after_a_valid_seal() {
        let (_, sha) = skills::portable("engineer", "ponytail").unwrap();
        for fields in [
            vec!["ponytail", VERSION, &sha, "PRIVATE"],
            vec!["ponytail", "v2", &sha, "explicit"],
            vec!["ponytail", VERSION, "PRIVATE", "explicit"],
            vec!["PRIVATE", VERSION, &sha, "explicit"],
            vec!["ponytail", VERSION, &sha],
        ] {
            assert!(choices("engineer", &fields).is_err());
        }
        let row = "engineer\tcodex@OpenAI\tplanned,skipped\t0\t\n";
        assert!(render("run", "id", row, &[]).is_ok());
        for body in [
            String::new(),
            format!("{row}{row}"),
            row.replace("engineer", "PRIVATE"),
            row.replace("codex@OpenAI", "PRIVATE"),
            row.replace("skipped", "verified"),
            row.replace('0', "2"),
            row.replace('\t', " "),
        ] {
            assert!(render("run", "id", &body, &[]).is_err());
        }
        assert!(state(Some("incomplete"), true).is_err());
        assert!(state(Some("ok"), false).is_err());
    }

    #[test]
    fn skills_cannot_replace_evidence_or_change_stage_outcome() {
        let temp = Temp::new().unwrap();
        let dir = project::create_run(&temp.path).unwrap();
        let id = super::super::id(&dir).unwrap();
        let path = dir.join(format!("skills-{id}.tsv"));
        std::fs::write(&path, "PRIVATE").unwrap();
        let team = scope::team("engineer dev codex\nreviewer rev claude").unwrap();
        let result = Trace::run(&dir, None)
            .unwrap()
            .observed(None, &team, |_| Ok("original"));
        assert_eq!(result.unwrap(), "original");
        assert_eq!(std::fs::read_to_string(path).unwrap(), "PRIVATE");
        assert!(attempt(&temp.path, id, None, None).is_err());
    }

    #[test]
    fn skills_count_a_started_client_even_on_timeout() {
        let temp = Temp::new().unwrap();
        let dir = project::create_run(&temp.path).unwrap();
        let id = super::super::id(&dir).unwrap();
        let mut team = scope::team("engineer dev codex\nreviewer rev claude").unwrap();
        let (text, digest) = skills::portable("engineer", "ponytail").unwrap();
        team[0].note_skill("ponytail", &digest, "default");
        let err = Trace::run(&dir, None)
            .unwrap()
            .observed(None, &team, |trace| {
                trace.worker(&team[0], |call| {
                    process::capture_started(
                        Command::new("/bin/sleep").arg("3"),
                        text.as_bytes(),
                        Duration::from_millis(40),
                        call.started,
                    )
                })
            })
            .unwrap_err();
        assert!(err.to_string().contains("timeout"));
        let out = attempt(&temp.path, id, None, None).unwrap();
        assert!(out.contains("status=planned,sent,failed calls=1 skill=ponytail version=v1"));
        assert!(out.contains("reason=default"));
        assert!(out.contains("status=planned,skipped calls=0"));
        assert!(!out.contains(&text));
    }
}
