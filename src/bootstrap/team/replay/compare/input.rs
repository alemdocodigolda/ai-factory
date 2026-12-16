use super::super::attempt::private;
use super::*;

struct Entry<'a> {
    id: &'a str,
    report: &'a str,
    usage: &'a str,
    origin: &'a str,
    environment: &'a str,
    repetition: u32,
}

fn entry(line: &str) -> Option<Entry<'_>> {
    let parts = line.split('\t').collect::<Vec<_>>();
    let [id, report, usage, environment, repeat, origin] = parts.as_slice() else {
        return None;
    };
    if !valid_digest(environment) || !matches!(*origin, "simulated" | "live") {
        return None;
    }
    let repetition = repeat.parse::<std::num::NonZeroU32>().ok()?.get();
    Some(Entry {
        id,
        report,
        usage,
        origin,
        environment,
        repetition,
    })
}

fn worker(report: &str) -> io::Result<Worker> {
    Ok(Worker {
        digest: field(report, "worker_sha256")?.into(),
        adapter: field(report, "adapter")?.into(),
        provider: field(report, "provider")?.into(),
        model: outcome::verify_model(report)
            .ok()
            .flatten()
            .filter(|_| field(report, "client_status").ok() == Some("returned")),
    })
}

fn elapsed(a: &Attempt, adapter: &str) -> Option<u64> {
    let mut lines = a.stages.lines();
    lines.next()?;
    let mut found = None;
    while let Some(line) = lines.next() {
        if line.starts_with("stop\t") {
            break;
        }
        let stage = reader::row(line, &mut lines).ok()?;
        if stage.role == a.case.role {
            if found.is_some() || stage.adapter != adapter {
                return None;
            }
            found = Some(stage.elapsed_ms);
        }
    }
    found.flatten()
}

fn usage(e: &Entry<'_>, role: &str, w: &Worker, skill: bool) -> Result<metrics::Usage> {
    let id = e.id;
    let path = Path::new("target/replays")
        .join(id)
        .join(format!("usage-{id}.tsv"));
    if !skill
        && e.usage == "-"
        && path
            .symlink_metadata()
            .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
    {
        return Ok(metrics::Usage::default());
    }
    let data = private(&path).map_err(|_| "stale_usage")?;
    if project::sha256(data.as_bytes()).map_err(|_| "stale_usage")? != e.usage {
        return Err("stale_usage");
    }
    let header = format!("v1\trun\t{id}\t-\n");
    let values = data.strip_prefix(&header).ok_or("stale_usage")?;
    readings(values, role, w, skill)
}

fn readings(values: &str, role: &str, w: &Worker, skill: bool) -> Result<metrics::Usage> {
    if skill {
        let model = w.model.ok_or("unverified_model")?;
        if values.split('\t').nth(4) != Some(model) {
            return Err("unverified_usage");
        }
    }
    if values.is_empty() {
        return Ok(metrics::Usage::default());
    }
    metrics::parse(values, role, w).ok_or("stale_usage")
}

fn quality(
    a: &Attempt,
    id: &str,
    version: Option<&guidance::Version<'_>>,
) -> Result<(&'static str, &'static str)> {
    if let Some(v) = version {
        v.validate(&Path::new("target/replays").join(id), &a.report)
            .map_err(|_| "invalid_guidance")?;
    } else if a.report.lines().any(|s| s.starts_with("guidance_")) {
        return Err("unexpected_guidance");
    }
    let outcome = outcome::compare(a, version).map_err(|_| "stale_evidence")?;
    if version.is_some() {
        return revisions::grade(a)
            .map(|v| (v, outcome.1))
            .map_err(|_| "invalid_guidance");
    }
    Ok(outcome)
}

// Restore the full approved prompt first. Only the declared instruction
// may differ. Even an optional test retention choice must remain fixed.
fn comparable_input(report: &str, skill: bool, guided: bool) -> Result<Option<String>> {
    if skill {
        return Ok(field(report, "retained_test").ok().map(str::to_owned));
    }
    if guided {
        return Ok(None);
    }
    Ok(Some(
        field(report, "input_sha256")
            .map_err(|_| "stale_evidence")?
            .into(),
    ))
}

fn observe(
    e: &Entry<'_>,
    a: &Attempt,
    w: &Worker,
    version: Option<&guidance::Version<'_>>,
) -> Result<Trial> {
    let (outcome, reason) = quality(a, e.id, version)?;
    let process = match process::assess(a) {
        process::Verdict::Pass(_) => "pass",
        process::Verdict::Violation(..) => "violation",
        process::Verdict::Inconclusive => "inconclusive",
    };
    let skill = field(&a.report, "skill").ok();
    Ok(Trial {
        skill: skill.map(str::to_owned),
        input: comparable_input(&a.report, skill.is_some(), version.is_some())?,
        reason,
        started: field(&a.report, "started_unix")
            .ok()
            .and_then(|s| s.parse().ok()),
        id: e.id.into(),
        outcome,
        process,
        failed: field(&a.report, "state").ok() != Some("complete"),
        timeout: field(&a.report, "client_status").ok() == Some("timeout")
            || a.stages.ends_with("stop\ttimeout\n"),
        elapsed: elapsed(a, &w.adapter),
        usage: usage(e, a.case.role, w, skill.is_some())?,
    })
}

fn attempt(e: &Entry<'_>, role: &str, reject_control: bool) -> Result<Option<Attempt<'static>>> {
    let a = Attempt::read(e.id).map_err(|_| "stale_evidence")?;
    if project::sha256(a.report.as_bytes()).map_err(|_| "stale_evidence")? != e.report {
        return Err("stale_evidence");
    }
    if a.case.role == "control" && !reject_control {
        println!("excluded_control={}", e.id);
        return Ok(None);
    }
    if role != a.case.role {
        return Err("wrong_role");
    }
    if field(&a.report, "mode").ok() != Some("trial") {
        return Err("fixed_simulation");
    }
    Ok(Some(a))
}

pub(super) fn read(
    path: &Path,
    side: &str,
    role: &str,
    ids: &mut BTreeSet<String>,
) -> Result<(Rows, Worker, String)> {
    let text = private(path).map_err(|_| "manifest")?;
    table(&text, Some(side), role, ids, None)
}

pub(super) fn table(
    text: &str,
    side: Option<&str>,
    role: &str,
    ids: &mut BTreeSet<String>,
    version: Option<&guidance::Version<'_>>,
) -> Result<(Rows, Worker, String)> {
    if !text.ends_with('\n') {
        return Err("manifest");
    }
    let mut rows = Rows::new();
    let mut config = None;
    for (index, line) in text.lines().enumerate() {
        let v = insert(
            &mut rows,
            &mut config,
            ids,
            role,
            line,
            version,
            side.is_none(),
        );
        if v.is_err()
            && let Some(side) = side
        {
            println!("manifest={side} line={}", index + 1);
        }
        v?;
    }
    if side.is_none() && rows.values().any(|trial| trial.skill.is_some()) {
        return Err("undeclared_skill");
    }
    let (worker, source) = config.ok_or("no_trials")?;
    Ok((rows, worker, source))
}

fn insert(
    rows: &mut Rows,
    config: &mut Option<(Worker, String)>,
    ids: &mut BTreeSet<String>,
    role: &str,
    line: &str,
    version: Option<&guidance::Version<'_>>,
    strict: bool,
) -> Result<()> {
    let e = entry(line).ok_or("manifest")?;
    if !ids.insert(e.id.into()) {
        return Err("duplicate_attempt");
    }
    let Some(a) = attempt(&e, role, strict || version.is_some())? else {
        return Ok(());
    };
    let w = worker(&a.report).map_err(|_| "stale_evidence")?;
    let key = Key {
        case: a.case.id.into(),
        version: a.case.version,
        repetition: e.repetition,
        environment: e.environment.into(),
    };
    let mut trial = observe(&e, &a, &w, version)?;
    if strict {
        models::check(&mut trial, &a);
    }
    if rows.insert(key, trial).is_some() {
        return Err("duplicate_case");
    }
    select(config, w, e.origin)
}

fn select(config: &mut Option<(Worker, String)>, w: Worker, source: &str) -> Result<()> {
    let Some((prior, origin)) = config else {
        *config = Some((w, source.into()));
        return Ok(());
    };
    if origin != source {
        return Err("mixed_origin");
    }
    if (&prior.digest, &prior.adapter, &prior.provider) != (&w.digest, &w.adapter, &w.provider) {
        return Err("mixed_worker");
    }
    if prior.model != w.model {
        prior.model = None;
    }
    Ok(())
}

#[test]
fn duration_requires_a_single_matching_worker() {
    let mut a = Attempt {
        case: super::super::CASES[4],
        report: String::new(),
        stages: String::new(),
    };
    let worker = "begin\tworker\treviewer\tcodex\nend\tok\t0\n";
    a.stages = format!("header\n{worker}");
    assert_eq!(elapsed(&a, "codex"), Some(0));
    assert_eq!(elapsed(&a, "claude"), None);
    a.stages.push_str(worker);
    assert_eq!(elapsed(&a, "codex"), None);
}
