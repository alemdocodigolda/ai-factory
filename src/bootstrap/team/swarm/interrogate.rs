//! Two independent opinions on a tested proposal. Neither is a delivery decision.
use super::super::{
    board,
    delivery::{self, Proposal},
    eligibility::Limits,
    evidence::{self, require},
    plan, project,
};
use super::{Job, Outcome, request};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    io::{self, Error},
    path::{Path, PathBuf},
};

const FORMAT: &str = "Interrogate the tested proposal independently. Reply CLEAR if no findings, REQUEST_CHANGES if unable to review, or up to 8 plain TSV rows within 8192 UTF-8 bytes. Five fields: RISK or DISPUTE, changed path:line (1-based), reproducible scenario, exact trimmed line from the candidate as evidence, minimal correction. Use - for missing evidence. No other text.";

pub(super) struct Review {
    proposal: Proposal,
    pub(super) context: String,
}

fn basis(root: &Path, run: &OsString, criteria: &OsString) -> io::Result<(Review, String)> {
    let id = run.to_str().ok_or(Error::other("run"))?;
    let dir = evidence::run_dir(root, id)?;
    let (report, _) = evidence::read_report(root, id)?;
    board::allows_delivery(root, id, &report)?;
    let proposal = delivery::proposal(root, &dir, &report)?;
    let criteria = evidence::private_record(Path::new(criteria))?;
    check(&criteria)?;
    let context = format!(
        "run={id} report_sha256={} patch_sha256={} criteria_sha256={}",
        project::sha256(report.as_bytes())?,
        evidence::digest(&report, "patch_sha256")?,
        project::sha256(criteria.as_bytes())?
    );
    let task = format!("Criteria:\n{criteria}Tested diff:\n{}", proposal.patch);
    Ok((Review { proposal, context }, task))
}

fn check(criteria: &str) -> io::Result<()> {
    require(
        criteria.len() <= 2000
            && criteria
                .lines()
                .all(|l| !l.trim().is_empty() && !l.chars().any(char::is_control)),
        "criteria",
    )
}

pub(super) fn jobs(
    options: &[OsString],
    limits: Limits<'_>,
) -> io::Result<(PathBuf, [Job; 2], Review)> {
    let [
        project,
        root,
        run,
        id,
        criteria,
        path,
        left,
        first,
        right,
        second,
    ] = options
    else {
        return Err(Error::other("review_options"));
    };
    require(
        [project, run, criteria].map(|f| f.to_str().unwrap_or_default())
            == ["--project", "--run", "--criteria"],
        "review_options",
    )?;
    let root = Path::new(root);
    let (review, task) = basis(root, id, path)?;
    let reviewer = |seat, flag, value| {
        let team = request::team(flag, value)?;
        let member = plan::member(&team, "reviewer")?;
        request::job(member, &limits, seat, "diff,criteria", FORMAT, &task)
    };
    Ok((
        root.to_path_buf(),
        [reviewer("a", left, first)?, reviewer("b", right, second)?],
        review,
    ))
}

pub(super) fn diversity(results: &[Outcome; 3]) -> &'static str {
    match (results[0].model, results[1].model) {
        (Some(a), Some(b)) if a == b => "same warning=same_model",
        (Some(_), Some(_)) => "verified",
        _ => "unverified warning=same_model_possible",
    }
}

fn fields(line: &str) -> Option<[&str; 5]> {
    let row: [&str; 5] = line
        .split('\t')
        .map(str::trim)
        .collect::<Vec<_>>()
        .try_into()
        .ok()?;
    if !matches!(row[0], "RISK" | "DISPUTE")
        || row
            .iter()
            .any(|v| v.is_empty() || v.chars().any(char::is_control))
    {
        return None;
    }
    Some(row)
}

pub(super) fn validate(answer: &str) -> Option<&str> {
    if answer == "CLEAR" {
        return Some(answer);
    }
    let mut rows = answer.lines();
    (answer.len() <= 8192
        && (1..=8).contains(&rows.clone().count())
        && rows.all(|line| fields(line).is_some()))
    .then_some(answer)
}

impl Review {
    fn supports(&self, location: &str, evidence: &str) -> Option<()> {
        let (path, n) = location.rsplit_once(':')?;
        let index = n.parse::<usize>().ok()?.checked_sub(1)?;
        let file = self.proposal.changed.iter().find(|f| *f == path)?;
        let line = self
            .proposal
            .candidate
            .get(Path::new(file))?
            .lines()
            .nth(index)?;
        (evidence == line.trim()).then_some(())
    }

    pub(super) fn merge(&self, a: &str, b: &str) -> String {
        let mut output = String::from("review=advisory human_review=required\n");
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for (seat, result) in [("a", a), ("b", b)] {
            if result == "CLEAR" {
                output.push_str(&format!("seat={seat} CLEAR\n"));
                continue;
            }
            for [position, location, scenario, proof, fix] in result.lines().filter_map(fields) {
                if [scenario, proof, fix].contains(&"-") || self.supports(location, proof).is_none()
                {
                    output.push_str(&format!(
                        "unsupported\t{seat}\t{position}\t{location}\t{scenario}\t{proof}\t{fix}\n"
                    ));
                    continue;
                }
                groups
                    .entry((location, scenario))
                    .or_default()
                    .push((seat, position, proof, fix));
            }
        }
        for ((location, scenario), findings) in groups {
            group(&mut output, location, scenario, findings);
        }
        output
    }
}

type Finding<'a> = (&'a str, &'a str, &'a str, &'a str);

fn group(output: &mut String, location: &str, scenario: &str, findings: Vec<Finding<'_>>) {
    let state = consensus(&findings);
    output.push_str(&format!("finding={state}\t{location}\t{scenario}\n"));
    let mut details = BTreeMap::<_, Vec<_>>::new();
    for (seat, position, proof, fix) in findings {
        let seats = details.entry((position, proof, fix)).or_default();
        if !seats.contains(&seat) {
            seats.push(seat);
        }
    }
    for ((position, proof, fix), seats) in details {
        output.push_str(&format!(
            "{}\t{position}\t{proof}\t{fix}\n",
            seats.join(",")
        ));
    }
}

fn consensus(entries: &[Finding<'_>]) -> &'static str {
    let (first, position, ..) = entries[0];
    if entries.iter().any(|e| e.1 != position) {
        "disagreement"
    } else if entries.iter().any(|e| e.0 != first) {
        "shared"
    } else {
        "single"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interrogate_bounded_rows_reject_incomplete_or_unexpected_output() {
        let base = "RISK\tsrc/a.rs:1\ttrigger\tcode\tfix";
        let full = format!("{base}{}", "x".repeat(8192 - base.len()));
        let rows = [base; 8].join("\n");
        assert_eq!(validate(&full), Some(full.as_str()));
        assert_eq!(validate(&rows), Some(rows.as_str()));
        for invalid in [
            "",
            "CLEAR\nother",
            "RISK\tmissing",
            "APPROVE",
            "RISK\tpath\t \tcode\tfix",
            "RISK\tpath\tcase\tcode\tbad\0text",
            &format!("{full}x"),
            &format!("{rows}\n{base}"),
            &base.replace("RISK", "OTHER"),
        ] {
            assert!(validate(invalid).is_none());
        }
    }
}
