use super::{
    super::{CASES, attempt::private, trial},
    *,
};
use crate::bootstrap::team::{
    Config, Member,
    eligibility::{Limits, destination, scope},
};
use std::cmp::Ordering;

pub(in crate::bootstrap::team) struct Selection {
    pub(in crate::bootstrap::team) model: Option<&'static str>,
    pub(in crate::bootstrap::team) reason: &'static str,
    pub(in crate::bootstrap::team) evidence_sha256: String,
    pub(in crate::bootstrap::team) report: String,
}

struct Options<'a> {
    left: &'a Path,
    right: &'a Path,
    prefer: &'a str,
    manual: Option<&'a str>,
}

fn options(args: &[OsString]) -> Option<Options<'_>> {
    let [l, left, r, right, p, prefer, rest @ ..] = args else {
        return None;
    };
    if l != "--left" || r != "--right" || p != "--prefer" {
        return None;
    }
    let prefer = prefer.to_str()?;
    let manual = match (prefer, rest) {
        ("duration" | "cost" | "manual", []) => None,
        ("manual", [flag, id]) if flag == "--model" => Some(id.to_str()?),
        _ => return None,
    };
    Some(Options {
        left: Path::new(left),
        right: Path::new(right),
        prefer,
        manual,
    })
}

fn cases(stage: &str, role: &str, profile: &str, workload: &str) -> Result<Vec<&'static str>> {
    if !matches!(
        (stage, role),
        ("run", "engineer" | "reviewer") | ("qa", "qa")
    ) {
        return Err("unevaluated_role");
    }
    let task = CASES
        .iter()
        .find(|c| c.id == workload && matches!(c.role, "engineer" | "qa"))
        .ok_or("unknown_workload")?;
    if !task.profile.eq_ignore_ascii_case(profile) {
        return Err("wrong_profile");
    }
    let required = CASES
        .iter()
        .filter(|c| c.role == role && c.origin == task.origin && c.goal == task.goal)
        .map(|c| c.id)
        .collect::<Vec<_>>();
    if required.is_empty() {
        return Err("wrong_workload");
    }
    Ok(required)
}

pub(super) fn check(trial: &mut Trial, attempt: &Attempt) {
    if trial.verified() && !mandatory(attempt.case.role, attempt.case.profile, &attempt.report) {
        trial.outcome = "inconclusive";
        trial.reason = "quality_unverified";
    }
}

fn mandatory(role: &str, profile: &str, report: &str) -> bool {
    !matches!((role, profile), ("engineer", "Rust"))
        || crate::bootstrap::team::quality::approved(report).is_ok()
}

struct Candidate {
    rows: Rows,
    worker: Worker,
    origin: String,
    manifest: String,
}

impl Candidate {
    fn read(path: &Path, role: &str, ids: &mut BTreeSet<String>) -> Result<Self> {
        let text = private(path).map_err(|_| "manifest")?;
        let (rows, worker, origin) = input::table(&text, None, role, ids, None)?;
        let manifest = project::sha256(text.as_bytes()).map_err(|_| "manifest")?;
        Ok(Self {
            rows,
            worker,
            origin,
            manifest,
        })
    }

    fn current(&self, member: &Member) -> Result<()> {
        let model = self.worker.model.ok_or("unverified_model")?;
        let adapter = member.adapter;
        if self.worker.adapter != adapter.id {
            return Err("wrong_adapter");
        }
        let fingerprint = trial::identity(adapter, adapter.path().as_deref(), Some(model))
            .map_err(|_| "unsupported_mode")?;
        if self.worker.digest != fingerprint {
            return Err("changed_worker");
        }
        Ok(())
    }

    fn report(&self, side: &str) -> String {
        let summary = metrics::side(side, &self.worker, self.rows.values().collect());
        let reason = self.exclusion().unwrap_or("none");
        let attempts = self
            .rows
            .iter()
            .map(|(key, t)| format!("{}@{}#{}={}", key.case, key.version, key.repetition, t.id))
            .collect::<Vec<_>>()
            .join(" ");
        format!(
            "{side}_manifest_sha256={}\n{side}_attempts={attempts}\n{summary}\n{side}_excluded={reason}",
            self.manifest
        )
    }

    fn exclusion(&self) -> Option<&'static str> {
        let any = |test: fn(&Trial) -> bool| self.rows.values().any(test);
        if any(|t| t.process != "pass") {
            return Some("mandatory_process");
        }
        if any(|t| t.failed || t.timeout) {
            return Some("failed_trial");
        }
        self.rows.values().find(|t| !t.verified()).map(|t| t.reason)
    }

    fn cost(&self) -> Result<(&str, u128)> {
        let totals = metrics::totals(&self.rows.values().collect::<Vec<_>>());
        if totals.len() > 1 {
            return Err("incompatible_currencies");
        }
        let (unit, (amount, known)) = totals.into_iter().next().ok_or("incomplete_cost")?;
        if known != self.rows.len() {
            return Err("incomplete_cost");
        }
        Ok((unit, amount))
    }

    fn median(&self) -> Result<u128> {
        self.rows
            .values()
            .map(|t| t.elapsed)
            .collect::<Option<Vec<_>>>()
            .and_then(metrics::middle)
            .ok_or("incomplete_duration")
    }
}

fn coverage(a: &Rows, b: &Rows, required: &[&str], now: u64) -> Result<()> {
    let pairs = revisions::matched(a, b)?;
    let mut counts = BTreeMap::new();
    for (key, left, right) in pairs {
        if !required.contains(&key.case.as_str()) {
            return Err("wrong_workload");
        }
        *counts.entry(key.case.as_str()).or_insert(0usize) += 1;
        for t in [left, right] {
            let age = t
                .started
                .and_then(|start| now.checked_sub(start))
                .ok_or("invalid_date")?;
            if age > 30 * 86400 {
                return Err("stale_trials");
            }
        }
    }
    if required
        .iter()
        .any(|id| counts.get(id).copied().unwrap_or_default() < 2)
    {
        return Err("insufficient_trials");
    }
    Ok(())
}

fn objective(a: &Candidate, b: &Candidate, prefer: &str) -> Result<Ordering> {
    if prefer == "duration" {
        return Ok(a.median()?.cmp(&b.median()?));
    }
    let (currency, left) = a.cost()?;
    let (other, right) = b.cost()?;
    if currency != other {
        return Err("incompatible_currencies");
    }
    // Among qualified candidates every matched attempt is a verified success.
    // The denominators are equal. Compare exact totals before display rounding.
    Ok(left.cmp(&right))
}

type Choice = (Option<&'static str>, &'static str);

fn manual(
    left: Option<&'static str>,
    right: Option<&'static str>,
    id: Option<&str>,
) -> Result<Choice> {
    let model = id.ok_or("manual_required")?;
    let id = left
        .into_iter()
        .chain(right)
        .find(|id| *id == model)
        .ok_or("manual_excluded")?;
    Ok((Some(id), "operator_choice"))
}

fn choose(a: &Candidate, b: &Candidate, opts: &Options<'_>) -> Result<Choice> {
    let valid = |c: &Candidate| c.worker.model.filter(|_| c.exclusion().is_none());
    let (left, right) = (valid(a), valid(b));
    if opts.prefer == "manual" {
        return manual(left, right, opts.manual);
    }
    if (left, right) == (None, None) {
        return Err("no_qualified_model");
    }
    let order = objective(a, b, opts.prefer)?;
    if let (Some(model), None) | (None, Some(model)) = (left, right) {
        return Ok((Some(model), "mandatory_checks"));
    }
    let winner = match order {
        Ordering::Less => left,
        Ordering::Greater => right,
        Ordering::Equal => return Err("tie"),
    };
    Ok((
        winner,
        if opts.prefer == "duration" {
            "median_duration"
        } else {
            "cost_per_verified_success"
        },
    ))
}

fn rank(
    a: &Candidate,
    b: &Candidate,
    opts: &Options<'_>,
    member: &Member,
    required: &[&str],
) -> Result<Choice> {
    coverage(
        &a.rows,
        &b.rows,
        required,
        trial::now().map_err(|_| "invalid_date")?,
    )?;
    a.current(member)?;
    b.current(member)?;
    if a.worker.model == b.worker.model {
        return Err("same_model");
    }
    choose(a, b, opts)
}

fn eligible(
    stage: &str,
    member: &Member,
    limits: &Limits<'_>,
) -> Result<(&'static str, &'static str)> {
    let role = member.role.id;
    let data = scope(stage, role).ok_or("invalid_scope")?;
    let route = destination(member.adapter).ok_or("unknown_destination")?;
    if let Some(reason) = limits.exclusion(member, route) {
        return Err(reason);
    }
    if member.name != member.role.default_name() || !member.guidance.is_empty() {
        return Err("changed_worker");
    }
    Ok((data, route))
}

pub(in crate::bootstrap::team) fn select(
    stage: &str,
    profile: &str,
    workload: &str,
    member: &Member,
    limits: &Limits<'_>,
    options_raw: &[OsString],
) -> Result<Selection> {
    let opts = options(options_raw).ok_or("invalid_options")?;
    let role = member.role.id;
    let required = cases(stage, role, profile, workload)?;
    let (data, route) = eligible(stage, member, limits)?;
    let mut ids = BTreeSet::new();
    let a = Candidate::read(opts.left, role, &mut ids)?;
    let b = Candidate::read(opts.right, role, &mut ids)?;
    if a.origin != b.origin {
        return Err("mixed_origin");
    }
    let context = format!(
        "stage={stage} role={role} profile={profile} workload={workload} worker={} route={route} scope={data} prefer={}",
        member.name, opts.prefer
    );
    let choice = rank(&a, &b, &opts, member, &required);
    selection(&a, &b, &context, choice)
}

fn selection(
    a: &Candidate,
    b: &Candidate,
    context: &str,
    choice: Result<Choice>,
) -> Result<Selection> {
    let (mut model, mut reason) = choice.unwrap_or_else(|reason| (None, reason));
    let mut report = format!(
        "{context}\norigin={}_declared\nmin_per_case=2 max_age_days=30\n{}\n{}\nrule={reason}",
        a.origin,
        a.report("left"),
        b.report("right")
    );
    if a.origin == "simulated"
        && let Some(id) = model.take()
    {
        report.push_str(&format!("\nhypothetical={id}"));
        reason = "simulated_only";
    }
    let evidence_sha256 = project::sha256(
        format!(
            "{report}\nselection={}\nreason={reason}\n",
            model.unwrap_or("manual")
        )
        .as_bytes(),
    )
    .map_err(|_| "invalid_evidence")?;
    Ok(Selection {
        model,
        reason,
        evidence_sha256,
        report,
    })
}

fn request(args: &[OsString]) -> Result<Selection> {
    let [stage, role, profile, workload, args @ ..] = args else {
        return Err("invalid_options");
    };
    let (limits, rest) = Limits::parse(args).ok_or("invalid_options")?;
    let [flag, team, opts @ ..] = rest else {
        return Err("invalid_options");
    };
    let config = Config::parse(flag, team).ok_or("invalid_options")?;
    let member = config
        .members()
        .map_err(|_| "invalid_team")?
        .into_iter()
        .find(|m| role == m.role.id)
        .ok_or("role_not_on_team")?;
    fn text(word: &OsString) -> &str {
        word.to_str().unwrap_or_default()
    }
    select(
        text(stage),
        text(profile),
        text(workload),
        &member,
        &limits,
        opts,
    )
}

pub(in crate::bootstrap::team) fn start(args: &[OsString]) -> ExitCode {
    match request(args) {
        Ok(s) => {
            println!(
                "{}\nselection={}\nreason={}\nevidence_sha256={}",
                s.report,
                s.model.unwrap_or("manual"),
                s.reason,
                s.evidence_sha256
            );
            if s.model.is_some() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err("invalid_options") => ExitCode::from(2),
        Err(reason) => {
            println!("selection=manual\nreason={reason}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests;
