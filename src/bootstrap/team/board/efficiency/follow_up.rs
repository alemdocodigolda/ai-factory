mod dashboard;
mod roles;
use super::*;
use crate::bootstrap::{
    catalogue::inputs::CASES,
    team::{
        feedback::recurring::{Finding, Problem},
        project::sha256,
        replay::{
            attempt::private,
            guidance::{self, Revision, Usage},
        },
    },
};
pub(in super::super) use dashboard::Comparison;
pub(in super::super) use roles::RolePairs;
use std::{collections::BTreeSet, io::Error};

const INVALID: &str = "Incompatible follow-up";

struct Change {
    problem: Problem,
    target: &'static str,
    version: u16,
    revision: String,
    original: String,
    proposed: String,
    link: String,
}

impl Change {
    fn read(root: &Path, path: &Path) -> io::Result<Self> {
        Self::verified(root, Revision::read(path)?)
    }

    fn verified(root: &Path, revision: Revision) -> io::Result<Self> {
        let project = sha256(root.canonicalize()?.as_os_str().as_encoded_bytes())?;
        require(
            revision.origin == "live" && project == revision.project,
            INVALID,
        )?;
        Self::from_plan(root, &revision.text)
    }

    fn from_plan(root: &Path, text: &str) -> io::Result<Self> {
        let (target, version, problem, link) = Self::observation(root, field(text, "target")?)?;
        Ok(Self {
            problem,
            target,
            version,
            link,
            revision: sha256(text.as_bytes())?,
            original: sha256(field(text, "current")?.as_bytes())?,
            proposed: sha256(field(text, "proposed")?.as_bytes())?,
        })
    }

    fn observation(root: &Path, target: &str) -> io::Result<(&'static str, u16, Problem, String)> {
        let refs = target.split('\t').collect::<Vec<_>>();
        let [target, run, report, id, attempt] = refs.as_slice() else {
            return Err(Error::other(INVALID));
        };
        let case = CASES
            .iter()
            .find(|c| c.id == *target)
            .ok_or(Error::other(INVALID))?;
        let problem = Problem::read(root, run, report, id)?;
        let link = format!(
            "original_run={run} original_feedback={id} case={target}@{} qualification={attempt}",
            case.version
        );
        Ok((case.id, case.version, problem, link))
    }

    fn matches(&self, used: &Usage) -> bool {
        self.target == used.target
            && self.revision == used.revision_sha256
            && self.original == used.current_sha256
            && self.proposed == used.guidance_sha256
    }
}

#[derive(Default)]
struct Count {
    eligible: usize,
    affected: usize,
    missing: usize,
}

impl Count {
    fn add(&mut self, finding: &Finding) {
        self.eligible += 1;
        match finding {
            Finding::Clean(_) => {}
            Finding::Repeat(_) => self.affected += 1,
            Finding::Missing => self.missing += 1,
        }
    }

    fn checked(&self) -> usize {
        self.eligible - self.missing
    }

    fn summary(&self, side: &str, note: &str) -> String {
        let checked = self.checked();
        let observed = if checked == 0 {
            "inconclusive".to_owned()
        } else {
            format!("{}/{checked}", self.affected)
        };
        format!(
            "side={side} guidance_sha256={note} eligible={} affected={} missing={} checked={checked} observed={observed}",
            self.eligible, self.affected, self.missing
        )
    }
}

#[derive(Default)]
struct Report {
    before: Count,
    after: Count,
    excluded: usize,
    seen: BTreeSet<String>,
    pairs: Option<Vec<dashboard::Pair>>,
}

impl Report {
    fn status(&self) -> &'static str {
        if self.before.eligible == 0
            || self.excluded > 0
            || self.before.missing > 0
            || self.after.missing > 0
        {
            "inconclusive"
        } else {
            "observed"
        }
    }

    fn show(&self, c: &Change) -> bool {
        println!("{} revision_sha256={}", c.link, c.revision);
        println!("{}", self.before.summary("baseline", &c.original));
        println!("{}", self.after.summary("later", &c.proposed));
        println!(
            "follow_up={} excluded={} causal_claim=none",
            self.status(),
            self.excluded
        );
        if self.after.affected > 0 {
            println!("recurrence=human_review");
        }
        self.status() == "observed"
    }
}

struct Row<'a> {
    qa: Sample<'a>,
    run: Sample<'a>,
    check: ResultCheck,
    qa_check: ResultCheck,
    finding: Finding,
}

fn plan(text: &str) -> io::Result<&str> {
    field(text, "trace")?
        .rsplit_once('\t')
        .map(|(_, plan)| plan)
        .filter(|id| *id != "-")
        .ok_or(Error::other(INVALID))
}

fn verify_headers(texts: &[String]) -> io::Result<()> {
    require(plan(&texts[0])? == plan(&texts[1])?, INVALID)?;
    require(
        field(&texts[0], "model_verification")? == "verified",
        INVALID,
    )
}

fn linked(qa: &Sample<'_>, run: &Sample<'_>) -> io::Result<()> {
    require(
        (qa.stage, qa.stop, run.stage, qa.profile) == ("qa", "-", "run", run.profile),
        INVALID,
    )?;
    for key in ["plan_sha256", "acceptance_sha256"] {
        require(
            digest(&qa.output, key)? == digest(&run.output, key)?,
            INVALID,
        )?;
    }
    require(
        sha256(qa.output.as_bytes())? == digest(&run.output, "review_sha256")?,
        INVALID,
    )
}

impl<'a> Row<'a> {
    fn read(
        root: &'a Path,
        change: &Change,
        keys: [&str; 2],
        texts: &'a [String],
    ) -> io::Result<Self> {
        let qa = selection::read(root, keys[0], &texts[0])?;
        let run = selection::read(root, keys[1], &texts[1])?;
        verify_headers(texts)?;
        linked(&qa, &run)?;
        Self::checked(root, change, qa, run)
    }

    fn checked(root: &Path, change: &Change, qa: Sample<'a>, run: Sample<'a>) -> io::Result<Self> {
        let qa_check = check(root, &qa)?;
        let check = check(root, &run)?;
        let mut finding = change.problem.check(root, run.id, &run.output)?;
        if matches!(finding, Finding::Clean(_)) && !verified(&check) {
            finding = Finding::Missing;
        }
        Ok(Self {
            qa,
            run,
            check,
            qa_check,
            finding,
        })
    }

    fn show(&self, label: &str, keys: [&str; 2]) {
        let (state, id) = result(&self.finding);
        println!(
            "side={label} qa_selection={} run_selection={} follow_up={state} feedback_id={id}",
            keys[0], keys[1]
        );
        show(&format!("{label}_qa"), &self.qa, &self.qa_check);
    }
}

fn result(finding: &Finding) -> (&'static str, &str) {
    match finding {
        Finding::Repeat(id) => ("reported", id.as_str()),
        Finding::Clean(id) => ("clean", id.as_str()),
        Finding::Missing => ("missing", "-"),
    }
}

fn verified(check: &ResultCheck) -> bool {
    check.checks == "passed"
        && matches!(check.human, "approve" | "pending")
        && matches!(check.quality, "passed" | "unsupported")
}

fn comparable(a: &Row<'_>, b: &Row<'_>, c: &Change) -> io::Result<()> {
    require(
        compatible(&a.qa, &b.qa) && compatible(&a.run, &b.run) && a.run.team == b.run.team,
        INVALID,
    )?;
    let ([x], [y]) = (a.qa.team.as_slice(), b.qa.team.as_slice()) else {
        return Err(Error::other(INVALID));
    };
    require(
        x.same_worker(y) && x.guidance == c.original && y.guidance == c.proposed,
        INVALID,
    )
}

fn evidence(root: &Path, keys: &[&str], data: &[String], c: &Change) -> io::Result<Usage> {
    require(guidance::usage(root, keys[0], &data[0])?.is_none(), INVALID)?;
    let used = guidance::usage(root, keys[2], &data[2])?.ok_or(Error::other(INVALID))?;
    require(c.matches(&used), INVALID)?;
    Ok(used)
}

impl Report {
    fn pair(&mut self, root: &Path, change: &Change, line: &str) -> io::Result<()> {
        let cols = line.split('\t').collect::<Vec<_>>();
        let keys: [&str; 4] = cols.try_into().map_err(|_| Error::other(INVALID))?;
        let data = keys
            .iter()
            .map(|key| selection::record(root, key))
            .collect::<io::Result<Vec<_>>>()?;
        let used = evidence(root, &keys, &data, change)?;
        let left = [keys[0], keys[1]];
        let right = [keys[2], keys[3]];
        let a = Row::read(root, change, left, &data[..2])?;
        let b = Row::read(root, change, right, &data[2..])?;
        comparable(&a, &b, change)?;
        self.unique([a.qa.id, a.run.id, b.qa.id, b.run.id])?;
        self.before.add(&a.finding);
        self.after.add(&b.finding);
        let number = self.position();
        if let Some(pairs) = &mut self.pairs {
            pairs.push((
                number,
                [dashboard::Side::capture(&a), dashboard::Side::capture(&b)],
            ));
        } else {
            println!("approval_sha256={}", used.approval_sha256);
            super::report(&a.run, &b.run, &a.check, &b.check);
            a.show("baseline", left);
            b.show("later", right);
        }
        Ok(())
    }

    fn position(&self) -> usize {
        self.before.eligible + self.excluded
    }

    fn collect(&mut self, root: &Path, change: &Change, text: &str) {
        for line in text.lines() {
            if self.pair(root, change, line).is_err() {
                self.excluded += 1;
                if self.pairs.is_none() {
                    println!("pair={} status=unverified_or_incompatible", self.position());
                }
            }
        }
    }

    fn unique(&mut self, ids: [&str; 4]) -> io::Result<()> {
        let set = ids.into_iter().map(str::to_owned).collect::<BTreeSet<_>>();
        require(set.len() == 4 && set.is_disjoint(&self.seen), INVALID)?;
        self.seen.extend(set);
        Ok(())
    }
}

fn report(root: &Path, path: &Path, pairs: &Path) -> Result<bool, &'static str> {
    let change = Change::read(root, path).map_err(|_| "revision")?;
    let text = private(pairs).map_err(|_| "pairs")?;
    Ok(observe(root, &change, &text))
}

fn observe(root: &Path, change: &Change, text: &str) -> bool {
    let mut report = Report::default();
    report.collect(root, change, text);
    report.show(change)
}

pub(in crate::bootstrap::team) fn start(root: &Path, plan: &Path, pairs: &Path) -> ExitCode {
    match report(root, plan, pairs) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(reason) => {
            println!("follow_up=inconclusive\nreason={reason}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests;
