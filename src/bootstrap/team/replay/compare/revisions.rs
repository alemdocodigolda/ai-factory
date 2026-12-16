use super::*;

mod tracking;

// Only a test already qualified for this exact catalogue case can earn credit.
// Unknown tests remain private and are never executed here.
pub(super) fn grade(a: &Attempt) -> io::Result<&'static str> {
    let report = &a.report;
    Ok(match (field(report, "state")?, field(report, "result")?) {
        ("complete", "review_required")
            if field(report, "qa_sha256")? == field(report, "acceptance_sha256")? =>
        {
            "pass"
        }
        ("failed", "invalid_reply")
            if a.stages.ends_with("stop\tinvalid_response\n") && !report.contains("qa_sha256=") =>
        {
            "fail"
        }
        _ => "inconclusive",
    })
}

pub(super) type Pair<'a> = (&'a Key, &'a Trial, &'a Trial);

fn group<'a>(case: &str, pairs: &[Pair<'a>], worker: Option<&Worker>) -> Result<Vec<Pair<'a>>> {
    let rows = pairs
        .iter()
        .copied()
        .filter(|(k, _, _)| k.case == case)
        .collect::<Vec<_>>();
    if let Some(worker) = worker {
        metrics::summary(worker, worker, &rows);
    }
    if rows.len() < 2 {
        return Err("insufficient_pairs");
    }
    Ok(rows)
}

fn signal(target: &[Pair<'_>], reserved: &[Pair<'_>]) -> &'static str {
    let mut all = target.iter().chain(reserved);
    if all
        .clone()
        .any(|(_, a, b)| [a.process, b.process].contains(&"violation"))
    {
        return "process_violation";
    }
    if all
        .clone()
        .any(|(_, a, b)| metrics::change(a, b) == "regression")
    {
        return "regression";
    }
    if all.any(|(_, a, b)| metrics::change(a, b) == "inconclusive") {
        return "inconclusive";
    }
    if !reserved.iter().all(|(_, _, b)| b.verified()) {
        return "reserved_not_preserved";
    }
    if target
        .iter()
        .any(|(_, a, b)| metrics::change(a, b) == "gain")
    {
        return "target_gain";
    }
    "no_target_gain"
}

fn decision(signal: &str, origin: &str) -> &'static str {
    match (signal, origin) {
        ("regression" | "process_violation", _) => "blocked",
        ("target_gain", "live") => "improved",
        _ => "inconclusive",
    }
}

pub(super) fn matched<'a>(a: &'a Rows, b: &'a Rows) -> Result<Vec<Pair<'a>>> {
    if a.len() != b.len() {
        return Err("unmatched");
    }
    let mut pairs = Vec::new();
    let mut environments = BTreeSet::new();
    for (key, t) in a {
        environments.insert(&key.environment);
        pairs.push((key, t, t.counterpart(key, b).ok_or("unmatched")?));
    }
    if environments.len() != 1 {
        return Err("mixed_environment");
    }
    Ok(pairs)
}

fn read(
    plan: &guidance::Revision,
    text: &str,
    side: Option<&str>,
    name: &str,
    ids: &mut BTreeSet<String>,
) -> Result<(Rows, Worker, String)> {
    let version = plan.version(name).map_err(|_| "invalid_version")?;
    let digest = project::sha256(text.as_bytes()).map_err(|_| "manifest")?;
    if let Some(side) = side {
        println!(
            "{side}_manifest_sha256={digest}\n{}",
            version.header.trim_end()
        );
    }
    let (rows, worker, origin) = input::table(text, side, "qa", ids, Some(&version))?;
    if origin != plan.origin {
        return Err("mixed_origin");
    }
    Ok((rows, worker, digest))
}

pub(in super::super) struct Assessment {
    pub decision: &'static str,
    pub worker: String,
    pub model: &'static str,
    pub left: String,
    pub right: String,
    proposed: Rows,
    manifests: String,
}

fn verdict(
    plan: &guidance::Revision,
    pairs: &[Pair<'_>],
    worker: Option<&Worker>,
) -> Result<&'static str> {
    if worker.is_some() {
        println!(
            "role=qa\norigin={}_declared\nwithheld_when_drafting=declared\ntarget={}",
            plan.origin, plan.target
        );
    }
    let target = group(plan.target, pairs, worker)?;
    if worker.is_some() {
        println!("reserved={}", plan.reserved);
    }
    let reserved = group(plan.reserved, pairs, worker)?;
    let signal = signal(&target, &reserved);
    let decision = decision(signal, &plan.origin);
    if worker.is_some() {
        println!("signal={signal}\nguidance={decision}");
    }
    Ok(decision)
}

// The CLI and the stage approval verify the exact same bytes and comparisons.
pub(in super::super) fn assess(
    plan: &guidance::Revision,
    left: &Path,
    right: &Path,
    show: bool,
) -> Result<Assessment> {
    let load = |path| super::super::attempt::private(path).map_err(|_| "manifest");
    evaluate(plan, &load(left)?, &load(right)?, show)
}

fn evaluate(plan: &guidance::Revision, left: &str, right: &str, show: bool) -> Result<Assessment> {
    let manifests = format!("{left}\n{right}");
    let mut ids = BTreeSet::new();
    let (a, wa, left) = read(plan, left, show.then_some("left"), "current", &mut ids)?;
    let (b, wb, right) = read(plan, right, show.then_some("right"), "proposed", &mut ids)?;
    let model = wa
        .model
        .filter(|_| wa == wb)
        .ok_or("worker_or_model_mismatch")?;
    let pairs = matched(&a, &b)?;
    let decision = verdict(plan, &pairs, show.then_some(&wa))?;
    Ok(Assessment {
        decision,
        worker: wa.digest,
        model,
        left,
        right,
        proposed: b,
        manifests,
    })
}

fn compare(path: &Path, left: &Path, right: &Path, track: bool) -> Result<bool> {
    let plan = guidance::Revision::read(path).map_err(|_| "invalid_revision")?;
    let result = assess(&plan, left, right, true)?;
    if !track {
        return Ok(true);
    }
    let proposed = field(&plan.text, "proposed").map_err(|_| "revision")?;
    let digest = project::sha256(proposed.as_bytes()).map_err(|_| "revision")?;
    println!("proposed_sha256={digest}");
    let status = result.track(path, &plan, true);
    match status {
        Ok(label) => println!("tracking={label}"),
        Err("regression") => println!("tracking=regression"),
        Err(reason) => println!("tracking=inconclusive\ntracking_reason={reason}"),
    }
    Ok(status.is_ok())
}

pub(super) fn start(path: &Path, left: &Path, right: &Path, track: bool) -> ExitCode {
    let status = match compare(path, left, right, track) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(reason) => {
            println!("guidance=inconclusive\nreason={reason}");
            if track {
                println!("tracking=inconclusive");
            }
            ExitCode::FAILURE
        }
    };
    println!("activated=false");
    status
}

#[cfg(test)]
mod tests {
    use super::*;
    use metrics::tests::trial;

    #[test]
    fn only_a_confirmed_malformed_answer_can_count_as_a_failure() {
        let mut a = Attempt {
            case: super::super::super::CASES[2],
            report: "state=failed\nresult=invalid_reply\n".into(),
            stages: "stop\ttimeout\n".into(),
        };
        assert_eq!(grade(&a).unwrap(), "inconclusive");
        a.stages = "stop\tinvalid_response\n".into();
        assert_eq!(grade(&a).unwrap(), "fail");
        a.report.push_str("qa_sha256=unverified\n");
        assert_eq!(grade(&a).unwrap(), "inconclusive");
        a.report = "state=complete\nresult=review_required\nacceptance_sha256=verified\n".into();
        assert!(grade(&a).is_err());
        a.report.push_str("qa_sha256=other\n");
        assert_eq!(grade(&a).unwrap(), "inconclusive");
        a.report = a.report.replace("other", "verified");
        assert_eq!(grade(&a).unwrap(), "pass");
    }

    fn key(case: &str, repetition: u32) -> Key {
        Key {
            case: case.into(),
            version: 1,
            repetition,
            environment: "fixed".into(),
        }
    }

    fn batch(id: &str, started: Option<u64>) -> Assessment {
        let mut sample = trial("pass", "pass");
        sample.started = started;
        sample.id = id.into();
        Assessment {
            decision: "improved",
            worker: "worker".into(),
            model: "model",
            left: "current".into(),
            right: id.into(),
            proposed: Rows::from([(key("target", 1), sample)]),
            manifests: format!("current\n\n{id}\n"),
        }
    }

    #[test]
    fn retained_requires_newer_independent_trials_of_the_same_worker() {
        // Unix second zero is a timestamp, distinct from a missing timestamp.
        assert_eq!(
            batch("next", Some(1)).against(&batch("first", Some(0))),
            Ok("retained")
        );
        let saved = batch("prior", Some(10));
        assert_eq!(saved.against(&saved), Ok("unchanged"));
        let mut next = batch("new", Some(11));
        assert_eq!(next.against(&saved), Ok("retained"));
        for date in [None, Some(9), Some(10)] {
            let other = batch("other", date);
            assert_eq!(other.against(&saved), Err("invalid_date"));
        }
        assert_eq!(next.against(&batch("prior", None)), Err("invalid_date"));
        let mut reused = batch("prior", Some(11));
        reused.manifests.push('\n');
        assert_eq!(reused.against(&saved), Err("reused_attempt"));
        next.worker = "changed".into();
        assert_eq!(next.against(&saved), Err("incompatible_baseline"));
        next.worker = saved.worker.clone();
        next.model = "other";
        assert_eq!(next.against(&saved), Err("incompatible_baseline"));
    }

    #[test]
    fn a_new_gain_cannot_hide_a_lost_success_and_incomplete_batches_never_pass() {
        let mut saved = batch("prior", Some(10));
        let mut next = batch("new", Some(11));
        next.proposed.values_mut().next().unwrap().outcome = "fail";
        assert_eq!(next.against(&saved), Err("regression"));
        next.proposed.values_mut().next().unwrap().outcome = "pass";
        next.decision = "blocked";
        assert_eq!(next.against(&saved), Err("regression"));
        next.decision = "inconclusive";
        assert_eq!(next.against(&saved), Err("unproven_gain"));
        saved.decision = "inconclusive";
        assert_eq!(next.against(&saved), Err("incompatible_baseline"));
    }

    #[test]
    fn decisions_require_proven_gain_and_no_mandatory_regression() {
        let target = key("target", 1);
        let reserve = key("reserved", 1);
        let good = trial("pass", "pass");
        let bad = trial("fail", "pass");
        let unknown = trial("inconclusive", "pass");
        let violation = trial("pass", "violation");
        let gain = (&target, &bad, &good);
        let preserved = (&reserve, &good, &good);
        let loss = (&reserve, &good, &bad);
        let win = signal(&[gain, gain], &[preserved, preserved]);
        assert_eq!(win, "target_gain");
        assert_eq!(decision(win, "live"), "improved");
        assert_eq!(decision(win, "simulated"), "inconclusive");
        let tie = signal(&[gain], &[loss]);
        assert_eq!(tie, "regression");
        assert_eq!(decision(tie, "live"), "blocked");
        let blocked = signal(&[gain, (&target, &bad, &violation)], &[loss]);
        assert_eq!(blocked, "process_violation");
        assert_eq!(decision(blocked, "live"), "blocked");
        assert_eq!(
            signal(&[gain], &[(&reserve, &violation, &good)]),
            "process_violation"
        );
        assert_eq!(
            signal(&[gain, (&target, &good, &bad)], &[preserved]),
            "regression"
        );
        assert_eq!(
            signal(&[gain], &[(&reserve, &good, &unknown)]),
            "inconclusive"
        );
        assert_eq!(
            signal(&[gain], &[(&reserve, &bad, &bad)]),
            "reserved_not_preserved"
        );
        assert_eq!(
            signal(&[(&target, &bad, &bad)], &[(&reserve, &bad, &good)]),
            "no_target_gain"
        );
        assert_eq!(decision("no_target_gain", "live"), "inconclusive");
    }

    #[test]
    fn matching_repetitions_with_different_worker_inputs_are_unpaired() {
        let k = key("target", 1);
        let mut a = trial("pass", "pass");
        a.input = Some("old".into());
        let mut b = trial("pass", "pass");
        b.input = Some("new".into());
        let left = Rows::from([(k, a)]);
        let right = Rows::from([(key("target", 1), b)]);
        assert!(matches!(matched(&left, &right), Err("unmatched")));
    }

    #[test]
    fn each_case_needs_two_complete_repetitions_in_the_same_environment() {
        let worker = Worker {
            digest: String::new(),
            adapter: String::new(),
            provider: String::new(),
            model: Some("fixed"),
        };
        let mut rows = Rows::new();
        let new = || trial("pass", "pass");
        rows.insert(key("target", 1), new());
        assert!(matched(&rows, &Rows::new()).is_err());
        assert!(group("target", &matched(&rows, &rows).unwrap(), Some(&worker)).is_err());
        rows.insert(key("target", 2), new());
        let pairs = matched(&rows, &rows).unwrap();
        assert_eq!(group("target", &pairs, Some(&worker)).unwrap().len(), 2);
        assert!(group("reserved", &pairs, Some(&worker)).is_err());
        rows.insert(
            Key {
                environment: "other".into(),
                ..key("reserved", 1)
            },
            new(),
        );
        assert!(matched(&rows, &rows).is_err());
    }
}
