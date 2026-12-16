pub(in crate::bootstrap::team) mod follow_up;
mod selection;

use super::super::{
    delivery,
    evidence::{digest, field, require},
    quality,
    roles::ROLES,
    stages::usage::amount,
};
use selection::{Costs, Sample};
use std::{ffi::OsString, io, path::Path, process::ExitCode};

#[derive(Default)]
pub(super) struct Selections {
    keys: std::collections::BTreeMap<String, Vec<String>>,
}

pub(super) struct Receipt {
    pub key: String,
    pub limit: u64,
    pub digest: String,
}

impl Selections {
    pub(super) fn read(root: &Path) -> io::Result<Self> {
        let mut traces = Self::default();
        for file in std::fs::read_dir(root.join(".factory"))? {
            let file = file?.file_name();
            let Some(key) = file
                .to_str()
                .and_then(|f| f.strip_prefix("selection-")?.strip_suffix(".tsv"))
            else {
                continue;
            };
            let Ok(text) = selection::record(root, key) else {
                continue;
            };
            if let Ok(trace) = field(&text, "trace") {
                traces
                    .keys
                    .entry(trace.to_owned())
                    .or_default()
                    .push(key.to_owned());
            }
        }
        Ok(traces)
    }

    pub(super) fn for_trace(
        &self,
        root: &Path,
        trace: &str,
        context: &str,
        profile: super::super::Profile,
    ) -> io::Result<Option<Receipt>> {
        let Some(keys) = self.keys.get(trace) else {
            return Ok(None);
        };
        let [key] = keys.as_slice() else {
            return Err(io::Error::other("selection"));
        };
        let text = selection::record(root, key)?;
        let sample = selection::read(root, key, &text)?;
        require(
            field(&text, "trace")? == trace
                && sample.context[0] == context
                && sample.profile == format!("{profile:?}"),
            "selection",
        )?;
        Ok(Some(Receipt {
            key: key.clone(),
            limit: sample.limit,
            digest: super::super::project::sha256(text.as_bytes())?,
        }))
    }
}

struct ResultCheck {
    state: &'static str,
    quality: &'static str,
    checks: &'static str,
    human: &'static str,
    metrics: Option<quality::Summary>,
}

fn human(root: &Path, s: &Sample<'_>) -> &'static str {
    match super::recorded(root, s.id, &s.output) {
        Ok(None) => "pending",
        Ok(Some(choice)) if super::reviewed_revision(&s.output).is_some() => choice,
        _ => "stale",
    }
}

fn team_matches(s: &Sample<'_>) -> bool {
    let roles = s
        .output
        .lines()
        .filter_map(|line| line.split_once('='))
        .filter(|(key, _)| ROLES.iter().any(|r| r.id == *key));
    let dispatches = s.output.lines().filter_map(|s| s.strip_prefix("dispatch="));
    let roles_in_team = s.team.iter().map(|w| w.role);
    roles.map(|(key, _)| key).eq(roles_in_team.clone())
        && dispatches.eq(roles_in_team.take(s.costs.calls))
        && s.team.iter().all(|w| w.matches(&s.output))
}

fn run_state<'a>(s: &'a Sample<'_>) -> io::Result<&'a str> {
    let text = &s.output;
    require(field(text, "profile")? == s.profile, "profile")?;
    digest(text, "base_sha256")?;
    digest(text, "acceptance_sha256")?;
    require(team_matches(s), "team")?;
    let state = field(text, "state")?;
    require(text.ends_with(&format!("state={state}\n")), "state")?;
    Ok(state)
}

fn completed(s: &Sample<'_>, result: &mut ResultCheck) -> io::Result<()> {
    let text = &s.output;
    if s.stop != "-" {
        require(field(text, "stop_stage")? == s.stop_stage, "stop")?;
        require(field(text, "stop_reason")? == s.stop, "stop")?;
        result.checks = "failed";
    } else {
        require(field(text, "base_satisfied")? == "true", "control")?;
        result.state = "already_satisfied";
        result.checks = "control";
    }
    Ok(())
}

fn review(root: &Path, s: &Sample<'_>, result: &mut ResultCheck) {
    let text = &s.output;
    result.state = "review_required";
    result.human = human(root, s);
    if s.profile == "Rust" {
        result.metrics = quality::bound(text).ok();
        result.quality = result
            .metrics
            .as_ref()
            .map_or("unavailable", quality::Summary::verdict);
    } else if matches!(field(text, "quality"), Ok("unsupported")) {
        result.quality = "unsupported";
    }
    if delivery::gates(text).is_ok()
        && digest(text, "candidate_sha256").is_ok()
        && digest(text, "patch_sha256").is_ok()
    {
        result.checks = "passed";
    }
}

fn check(root: &Path, s: &Sample<'_>) -> io::Result<ResultCheck> {
    let mut result = ResultCheck {
        state: if s.stop == "-" { "complete" } else { "failed" },
        quality: "unavailable",
        checks: "unverified",
        human: "not_assessed",
        metrics: None,
    };
    if s.stage == "run" {
        match (run_state(s)?, s.stop == "-") {
            ("failed", false) | ("already_satisfied", true) => completed(s, &mut result)?,
            ("review_required", true) => review(root, s, &mut result),
            _ => return Err(io::Error::other("state")),
        }
    }
    Ok(result)
}

impl ResultCheck {
    fn passed(&self) -> bool {
        self.checks == "passed"
            && self.quality == "passed"
            && matches!(self.human, "approve" | "pending")
    }
    fn regression(&self, other: &Self) -> bool {
        self.state != "failed" && other.state == "failed"
            || self.quality == "passed" && other.quality == "failed"
            || matches!(self.human, "approve" | "pending")
                && matches!(other.human, "decline" | "changes")
    }
}

fn inputs(report: &str) -> Vec<&str> {
    let mut lines = report
        .lines()
        .filter(|line| {
            line.split_once('=').is_some_and(|(key, _)| {
                matches!(
                    key,
                    "issue"
                        | "repository"
                        | "branch"
                        | "revision"
                        | "goal_sha256"
                        | "file"
                        | "base_sha256"
                        | "acceptance_sha256"
                        | "security_required"
                        | "plan_sha256"
                        | "review_sha256"
                )
            })
        })
        .collect::<Vec<_>>();
    lines.sort_unstable();
    lines
}

// A failed base may stop before a test count is available.
fn same_tests(a: &Sample<'_>, b: &Sample<'_>) -> bool {
    match (
        field(&a.output, "base_passed"),
        field(&b.output, "base_passed"),
    ) {
        (Ok(x), Ok(y)) => x == y,
        _ => a.stop_stage == "base" || b.stop_stage == "base",
    }
}

fn compatible(a: &Sample<'_>, b: &Sample<'_>) -> bool {
    a.stage == b.stage
        && a.profile == b.profile
        && a.context == b.context
        && (a.stage != "run" || (same_tests(a, b) && inputs(&a.output) == inputs(&b.output)))
}

fn show(side: &str, s: &Sample<'_>, check: &ResultCheck) {
    println!(
        "side={side} attempt={} ceiling={} limit={} calls={} elapsed_ms={} state={} stop={} quality={} checks={} human={}",
        s.id,
        s.team.len(),
        s.limit,
        s.costs.calls,
        s.elapsed,
        check.state,
        s.stop,
        check.quality,
        check.checks,
        check.human
    );
    for row in &s.steps {
        if let Some(ms) = row.elapsed_ms {
            println!(
                "side={side} step={} status={} duration_ms={ms}",
                selection::step(row),
                row.outcome
            );
        }
    }
    if let Some(m) = &check.metrics {
        println!(
            "side={side} functions={} coverage_min_pct={} crap_max={}",
            m.functions, m.coverage, m.crap
        );
    }
    if s.costs.units.is_empty() {
        println!("side={side} cost=unavailable");
    }
    for (unit, (n, known)) in &s.costs.units {
        println!(
            "side={side} cost={} {unit} ({}/{})",
            amount(*n),
            known,
            s.costs.calls
        );
    }
}

fn changes(a: &Sample<'_>, b: &Sample<'_>) {
    for role in ROLES {
        let left = a.team.iter().find(|w| w.role == role.id);
        let right = b.team.iter().find(|w| w.role == role.id);
        if left != right {
            let name = |w: Option<&selection::Assignment<'_>>| {
                w.map_or("-".into(), |w| format!("{}/{}", w.adapter, w.model))
            };
            println!(
                "changed={} baseline={} candidate={}",
                role.id,
                name(left),
                name(right)
            );
        }
    }
}

fn whole(cost: &Costs) -> Option<(&str, u128)> {
    if cost.units.len() != 1 {
        return None;
    }
    let (currency, (amount, known)) = cost.units.iter().next()?;
    (*known == cost.calls).then_some((currency.as_str(), *amount))
}

fn saving(a: &Costs, b: &Costs) -> Option<(i128, u128)> {
    let (currency, x) = whole(a)?;
    let (other, y) = whole(b)?;
    if currency != other || x == 0 {
        return None;
    }
    let delta = x as i128 - y as i128;
    Some((delta, (delta.unsigned_abs() * 10000 + x / 2) / x))
}

fn measures(a: &Sample<'_>, b: &Sample<'_>, x: &ResultCheck, y: &ResultCheck) -> &'static str {
    let (Some(m), Some(n)) = (&x.metrics, &y.metrics) else {
        return "unavailable";
    };
    if m.functions != n.functions
        || field(&a.output, "candidate_sha256").ok() != field(&b.output, "candidate_sha256").ok()
    {
        return "incomparable";
    }
    if n.coverage < m.coverage || n.crap > m.crap {
        "regression"
    } else {
        "preserved"
    }
}

fn verdict(x: &ResultCheck, y: &ResultCheck, changes: &str, reduced: bool) -> &'static str {
    if x.regression(y) || changes == "regression" {
        return "regression";
    }
    if changes != "preserved" || !x.passed() || !y.passed() {
        return "inconclusive";
    }
    if reduced {
        "observed_reduction"
    } else {
        "no_reduction"
    }
}

fn report(a: &Sample<'_>, b: &Sample<'_>, x: &ResultCheck, y: &ResultCheck) {
    println!("comparison=matched stage={} profile={}", a.stage, a.profile);
    show("baseline", a, x);
    show("candidate", b, y);
    changes(a, b);
    let calls = a.costs.calls as i64 - b.costs.calls as i64;
    let time = a.elapsed as i128 - b.elapsed as i128;
    let ceiling = a.team.len() as i64 - b.team.len() as i64;
    println!("ceiling_reduction={ceiling} call_reduction={calls} time_reduction_ms={time}");
    let cost = saving(&a.costs, &b.costs);
    if let Some((delta, hundredths)) = cost {
        let sign = if delta < 0 { "-" } else { "" };
        println!(
            "cost_reduction_pct={sign}{}.{:02}",
            hundredths / 100,
            hundredths % 100
        );
    } else {
        println!("cost_reduction_pct=unavailable");
    }
    let reduced = calls > 0 || time > 0 || cost.is_some_and(|c| c.0 > 0);
    let measures = measures(a, b, x, y);
    println!(
        "measures={measures}\nverdict={}",
        verdict(x, y, measures, reduced)
    );
}

fn compare(root: &Path, left: &str, right: &str) -> Result<(), &'static str> {
    let first = selection::record(root, left).map_err(|_| "baseline")?;
    let a = selection::read(root, left, &first).map_err(|_| "baseline")?;
    let second = selection::record(root, right).map_err(|_| "candidate")?;
    let b = selection::read(root, right, &second).map_err(|_| "candidate")?;
    if a.id == b.id {
        return Err("duplicate");
    }
    if !compatible(&a, &b) {
        return Err("incompatible");
    }
    let x = check(root, &a).map_err(|_| "baseline")?;
    let y = check(root, &b).map_err(|_| "candidate")?;
    report(&a, &b, &x, &y);
    Ok(())
}

pub(in crate::bootstrap) fn start(args: &[OsString]) -> ExitCode {
    let [_, root, baseline, a, candidate, b] = args else {
        return ExitCode::from(2);
    };
    if baseline != "--baseline" || candidate != "--candidate" {
        return ExitCode::from(2);
    }
    if a == b {
        println!("comparison=inconclusive\nreason=duplicate");
        return ExitCode::FAILURE;
    }
    match compare(
        Path::new(root).components().as_path(),
        a.to_str().unwrap_or_default(),
        b.to_str().unwrap_or_default(),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            println!("comparison=inconclusive\nreason={reason}");
            ExitCode::FAILURE
        }
    }
}
