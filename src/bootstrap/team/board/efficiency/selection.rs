use super::super::super::{
    super::AGENTS,
    evidence::{
        bounded, digest, field, open_regular, profile, read_local, require, valid_digest,
        validate_id,
    },
    project::sha256,
    roles::ROLES,
    stages::{
        reader::{self, Record, Stage},
        usage::{micros, number},
    },
};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Error},
    iter::Peekable,
    os::unix::fs::MetadataExt,
    path::Path,
    str::Lines,
};

type Rows<'a> = Peekable<Lines<'a>>;
const INVALID: &str = "Invalid selection";

fn take<'a>(rows: &mut Rows<'a>, name: &str) -> io::Result<&'a str> {
    rows.next()
        .and_then(|line| line.strip_prefix(name))
        .ok_or(Error::other(INVALID))
}

pub(super) fn record(root: &Path, key: &str) -> io::Result<String> {
    require(valid_digest(key), INVALID)?;
    let dir = root.join(".factory");
    require(
        super::super::project_dir(root) && super::super::project_dir(&dir),
        INVALID,
    )?;
    let path = dir.join(format!("selection-{key}.tsv"));
    let file = open_regular(&path, File::options().read(true))?;
    require(file.metadata()?.mode() & 0o077 == 0, INVALID)?;
    let text = bounded(&file, 65536)?;
    text.ends_with('\n')
        .then_some(text)
        .ok_or(Error::other(INVALID))
}

#[derive(PartialEq)]
pub(super) struct Assignment<'a> {
    pub role: &'a str,
    pub adapter: &'a str,
    pub model: &'a str,
    binding: &'a str,
    identity: &'a str,
    pub(super) guidance: &'a str,
}

impl Assignment<'_> {
    pub(super) fn same_worker(&self, other: &Self) -> bool {
        self.binding == other.binding && self.identity == other.identity
    }
    pub fn matches(&self, text: &str) -> bool {
        let binding = self
            .binding
            .split('\t')
            .skip(1)
            .take(3)
            .collect::<Vec<_>>()
            .join(" ");
        field(text, self.role).is_ok_and(|value| value == binding)
    }
}

fn assignment(line: &str) -> io::Result<Assignment<'_>> {
    let fields = line.split('\t').collect::<Vec<_>>();
    let [role, name, adapter, provider, model, identity, guidance] = fields.as_slice() else {
        return Err(Error::other(INVALID));
    };
    let agent = AGENTS
        .iter()
        .find(|a| (a.id, a.provider) == (*adapter, *provider))
        .ok_or(Error::other(INVALID))?;
    require(*model == "-" || agent.trial_model(model).is_some(), INVALID)?;
    require(valid_digest(identity) && valid_digest(guidance), INVALID)?;
    require(!name.is_empty(), INVALID)?;
    let binding = line.rsplitn(3, '\t').last().unwrap();
    Ok(Assignment {
        role,
        adapter,
        model,
        binding,
        identity,
        guidance,
    })
}

fn assignments<'a>(rows: &mut Rows<'a>, stage: &str) -> io::Result<Vec<Assignment<'a>>> {
    let mut team = Vec::new();
    while let Some(line) = rows.next_if(|s| s.starts_with("assignment=")) {
        team.push(assignment(&line["assignment=".len()..])?);
    }
    let names = team.iter().map(|w| w.role).collect::<Vec<_>>();
    let valid = match stage {
        "plan" => names == ["product", "architect"],
        "qa" => names == ["qa"],
        "run" => ROLES
            .iter()
            .filter(|r| r.required() || names.contains(&r.id))
            .map(|r| r.id)
            .eq(names.iter().copied()),
        _ => return Err(Error::other(INVALID)),
    };
    require(valid, INVALID)?;
    Ok(team)
}

#[derive(Default)]
pub(super) struct Costs {
    pub units: BTreeMap<String, (u128, usize)>,
    pub calls: usize,
}

impl Costs {
    fn add(&mut self, worker: &Assignment<'_>, line: &str) -> io::Result<&'static str> {
        let fields = line.split('\t').collect::<Vec<_>>();
        let [
            "worker",
            role,
            client,
            provider,
            model,
            _,
            _,
            _,
            _,
            price,
            currency,
        ] = fields.as_slice()
        else {
            return Err(Error::other(INVALID));
        };
        let agent = AGENTS.iter().find(|a| a.id == worker.adapter).unwrap();
        require(
            (*role, *client, *provider) == (worker.role, agent.id, agent.provider),
            INVALID,
        )?;
        self.calls += 1;
        if let Some(value) = micros(price, currency) {
            let value_by_unit = self.units.entry((*currency).into()).or_default();
            value_by_unit.0 += u128::from(value);
            value_by_unit.1 += 1;
        }
        Ok(agent.trial_model(model).unwrap_or("-"))
    }
}

fn model_proof(
    rows: &mut Rows<'_>,
    requested: &str,
    reported: &str,
    returned: bool,
    failed: bool,
) -> io::Result<()> {
    let expected = if returned && reported == requested {
        "verified"
    } else {
        "unverified"
    };
    require(take(rows, "reported_model=")? == reported, INVALID)?;
    require(take(rows, "model_verification=")? == expected, INVALID)?;
    require(failed || expected == "verified", INVALID)
}

fn response(
    rows: &mut Rows<'_>,
    worker: &Assignment<'_>,
    model: &str,
    failed: bool,
) -> io::Result<()> {
    let status = take(rows, "client_status=")?;
    let returned = status == "returned";
    require(
        returned || failed && matches!(status, "unavailable" | "timeout" | "failed"),
        INVALID,
    )?;
    if worker.model != "-" {
        model_proof(rows, worker.model, model, returned, failed)?;
    }
    if failed {
        rows.next_if(|s| matches!(*s, "result=invalid_reply" | "result=refused"));
    }
    Ok(())
}

fn calls(
    rows: &mut Rows<'_>,
    usage: &str,
    team: &[Assignment<'_>],
    stages: &[Stage],
) -> io::Result<Costs> {
    let mut costs = Costs::default();
    let mut lines = usage.lines().skip(1);
    for stage in stages.iter().filter(|s| s.name == "worker") {
        let failed = stage.outcome == "failed";
        if matches!(
            (failed, rows.peek()),
            (true, Some(&"blocked=identity" | &"blocked=allowance"))
        ) {
            rows.next();
            break;
        }
        let worker = team.get(costs.calls).ok_or(Error::other(INVALID))?;
        require(take(rows, "dispatch=")? == worker.binding, INVALID)?;
        let model = costs.add(worker, lines.next().ok_or(Error::other(INVALID))?)?;
        response(rows, worker, model, failed)?;
    }
    lines
        .next()
        .is_none()
        .then_some(costs)
        .ok_or(Error::other(INVALID))
}

pub(super) fn step(row: &Stage) -> &'static str {
    if row.name == "worker" {
        row.role
    } else {
        row.name
    }
}
fn sequence(
    stage: &str,
    team: &[Assignment<'_>],
    stages: &Record,
    satisfied: bool,
) -> io::Result<()> {
    let mut expected = Vec::new();
    if stage == "run" {
        expected.push(("base", "-"));
    }
    if satisfied {
        expected.extend([("workers", "-"), ("candidate", "-")]);
    } else {
        for w in team {
            expected.push((w.role, w.adapter));
            if w.role == "engineer" {
                expected.push(("candidate", "-"));
            }
        }
    }
    if stages.stop.is_some() {
        expected.truncate(stages.rows.len());
    }
    require(
        stages
            .rows
            .iter()
            .map(|row| (step(row), row.adapter))
            .eq(expected),
        INVALID,
    )?;
    outcomes(stages, satisfied)
}

fn outcomes(stages: &Record, satisfied: bool) -> io::Result<()> {
    for (i, s) in stages.rows.iter().enumerate() {
        let outcome = if satisfied && i > 0 {
            "skipped"
        } else if stages.stop.is_some() && i + 1 == stages.rows.len() {
            "failed"
        } else {
            "ok"
        };
        require(s.outcome == outcome, INVALID)?;
    }
    Ok(())
}

fn finish(rows: &mut Rows<'_>, stages: &Record) -> io::Result<(&'static str, &'static str)> {
    let (state, stage, reason) = if let Some(stop) = stages.stop {
        let last = stages.rows.last().ok_or(Error::other(INVALID))?;
        let stage = step(last);
        require(take(rows, "stop_stage=")? == stage, INVALID)?;
        require(take(rows, "stop_reason=")? == stop.code(), INVALID)?;
        ("failed", stage, stop.code())
    } else {
        ("complete", "-", "-")
    };
    require(take(rows, "state=")? == state, INVALID)?;
    rows.next()
        .is_none()
        .then_some((stage, reason))
        .ok_or(Error::other(INVALID))
}

pub(super) struct Sample<'a> {
    pub id: &'a str,
    pub stage: &'a str,
    pub profile: &'a str,
    pub context: [&'a str; 3],
    pub team: Vec<Assignment<'a>>,
    pub limit: u64,
    pub costs: Costs,
    pub elapsed: u128,
    pub steps: Vec<Stage>,
    pub stop_stage: &'static str,
    pub stop: &'static str,
    pub output: String,
}

fn linked(root: &Path, dir: &str, name: &str, hash: &str) -> io::Result<String> {
    let (text, _) = read_local(root, dir, name)?;
    require(sha256(text.as_bytes())? == hash, INVALID)?;
    Ok(text)
}

fn context<'a>(rows: &mut Rows<'a>) -> io::Result<[&'a str; 3]> {
    let context = [
        take(rows, "context_sha256=")?,
        take(rows, "checks_sha256=")?,
        take(rows, "environment_sha256=")?,
    ];
    require(context.iter().all(|v| valid_digest(v)), INVALID)?;
    Ok(context)
}

fn header<'a>(key: &str, text: &'a str, rows: &mut Rows<'a>) -> io::Result<(&'a str, &'a str)> {
    require(rows.next() == Some("format=1"), INVALID)?;
    require(take(rows, "selection_sha256=")? == key, INVALID)?;
    let stage = take(rows, "stage=")?;
    profile(text)?;
    Ok((stage, take(rows, "profile=")?))
}

struct Attempt<'a> {
    root: &'a Path,
    dir: &'a str,
    id: &'a str,
    stages: Record,
    usage: String,
}

fn timed_file(
    root: &Path,
    dir: &str,
    header: &str,
    text: &str,
    name: &str,
    hash: &str,
) -> io::Result<String> {
    let data = linked(root, dir, name, digest(text, hash)?)?;
    require(
        data.lines().next() == Some(header) && data.ends_with('\n'),
        INVALID,
    )?;
    Ok(data)
}

fn trace<'a>(
    root: &'a Path,
    text: &'a str,
    stage: &str,
    header: &'a str,
) -> io::Result<Attempt<'a>> {
    let fields = header.split('\t').collect::<Vec<_>>();
    let ["v1", phase, id, plan] = fields.as_slice() else {
        return Err(Error::other(INVALID));
    };
    require(*phase == stage, INVALID)?;
    validate_id(id)?;
    let (dir, trace) = if stage == "qa" {
        (*plan, format!("qa-{id}.tsv"))
    } else {
        (*id, "stages-v1.tsv".into())
    };
    let read = |name: &str, hash: &str| timed_file(root, dir, header, text, name, hash);
    let stages = reader::parse(&read(&trace, "stages_sha256")?, stage, id)?;
    let usage = read(&format!("usage-{id}.tsv"), "usage_sha256")?;
    Ok(Attempt {
        root,
        dir,
        id,
        stages,
        usage,
    })
}

impl Attempt<'_> {
    fn output(&self, stage: &str, stop: &str, hash: &str) -> io::Result<String> {
        let file = match (stage, stop) {
            ("run", _) => "report.txt",
            ("plan", "-") => "plan.txt",
            ("qa", "-") => "review.txt",
            _ => {
                require(hash == "-", INVALID)?;
                return Ok(String::new());
            }
        };
        let text = linked(self.root, self.dir, file, hash)?;
        if stage == "qa" {
            digest(&text, "plan_sha256").and_then(|_| digest(&text, "acceptance_sha256"))?;
        }
        Ok(text)
    }
}

fn limit(rows: &mut Rows<'_>) -> io::Result<u64> {
    number(take(rows, "max_calls=")?).ok_or(Error::other(INVALID))
}

pub(super) fn read<'a>(root: &'a Path, key: &str, text: &'a str) -> io::Result<Sample<'a>> {
    let mut rows = text.lines().peekable();
    let (stage, profile) = header(key, text, &mut rows)?;
    let context = context(&mut rows)?;
    let limit = limit(&mut rows)?;
    let team = assignments(&mut rows, stage)?;
    require(team.len() as u64 <= limit, INVALID)?;
    let trace = trace(root, text, stage, take(&mut rows, "trace=")?)?;
    trace.sample(&mut rows, stage, profile, context, limit, team)
}

impl<'a> Attempt<'a> {
    fn sample(
        self,
        rows: &mut Rows<'a>,
        stage: &'a str,
        profile: &'a str,
        context: [&'a str; 3],
        limit: u64,
        team: Vec<Assignment<'a>>,
    ) -> io::Result<Sample<'a>> {
        let stages = &self.stages;
        let costs = calls(rows, &self.usage, &team, &stages.rows)?;
        take(rows, "stages_sha256=")?;
        take(rows, "usage_sha256=")?;
        let hash = take(rows, "output_sha256=")?;
        let (stop_stage, stop) = finish(rows, stages)?;
        let output = self.output(stage, stop, hash)?;
        sequence(
            stage,
            &team,
            stages,
            output.ends_with("state=already_satisfied\n"),
        )?;
        let elapsed = stages
            .rows
            .iter()
            .filter_map(|s| s.elapsed_ms)
            .map(u128::from)
            .sum();
        Ok(Sample {
            id: self.id,
            stop_stage,
            stage,
            profile,
            context,
            team,
            limit,
            costs,
            elapsed,
            steps: self.stages.rows,
            stop,
            output,
        })
    }
}
