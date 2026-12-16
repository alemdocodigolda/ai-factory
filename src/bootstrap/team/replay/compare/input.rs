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

fn usage(e: &Entry<'_>, role: &str, w: &Worker) -> Result<metrics::Usage> {
    let id = e.id;
    let path = Path::new("target/replays")
        .join(id)
        .join(format!("usage-{id}.tsv"));
    if e.usage == "-"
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
    Ok(Trial {
        // Only a guidance comparison deliberately varies the input.
        input: if version.is_some() {
            None
        } else {
            Some(
                field(&a.report, "input_sha256")
                    .map_err(|_| "stale_evidence")?
                    .into(),
            )
        },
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
        usage: usage(e, a.case.role, w)?,
    })
}

#[derive(Clone, Copy)]
pub(super) enum Mode<'a> {
    Cli(&'a str),
    Panel,
    Strict,
}

fn control(mode: Mode<'_>, guided: bool, id: &str) -> Result<Option<Attempt<'static>>> {
    if guided || matches!(mode, Mode::Strict) {
        return Err("wrong_role");
    }
    if matches!(mode, Mode::Cli(_)) {
        println!("excluded_control={id}");
    }
    Ok(None)
}

fn attempt(
    e: &Entry<'_>,
    role: &str,
    mode: Mode<'_>,
    guided: bool,
) -> Result<Option<Attempt<'static>>> {
    let a = Attempt::read(e.id).map_err(|_| "stale_evidence")?;
    if project::sha256(a.report.as_bytes()).map_err(|_| "stale_evidence")? != e.report {
        return Err("stale_evidence");
    }
    if a.case.role == "control" {
        return control(mode, guided, e.id);
    }
    if role != a.case.role {
        return Err("wrong_role");
    }
    if field(&a.report, "mode").ok() != Some("trial") {
        return Err("fixed_simulation");
    }
    if matches!(mode, Mode::Panel) {
        check_directory(e.id, &a.report)?;
    }
    Ok(Some(a))
}

fn check_directory(id: &str, report: &str) -> Result<()> {
    let dir = Path::new("target/replays").join(id);
    let digest = super::super::trial::location(&dir).map_err(|_| "stale_evidence")?;
    if field(report, "location_sha256").ok() != Some(&digest) {
        return Err("stale_evidence");
    }
    Ok(())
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
    decode(
        text,
        side.map_or(Mode::Strict, Mode::Cli),
        role,
        ids,
        version,
    )
}

pub(super) fn decode(
    text: &str,
    mode: Mode<'_>,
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
        let v = insert(&mut rows, &mut config, ids, role, line, version, mode);
        if v.is_err()
            && let Mode::Cli(side) = mode
        {
            println!("manifest={side} line={}", index + 1);
        }
        v?;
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
    mode: Mode<'_>,
) -> Result<()> {
    let e = entry(line).ok_or("manifest")?;
    if !ids.insert(e.id.into()) {
        return Err("duplicate_attempt");
    }
    let Some(a) = attempt(&e, role, mode, version.is_some())? else {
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
    if matches!(mode, Mode::Strict) {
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
