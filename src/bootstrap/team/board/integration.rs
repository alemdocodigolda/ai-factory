use super::{decision::Response, history::timestamp, receipt::Delivery};
use crate::bootstrap::{
    team::{
        delivery,
        evidence::{field, run_dir},
        project,
    },
    utc_ms,
};
use std::path::Path;

pub(super) struct Integration {
    pub sha: String,
    pub ms: u64,
    pub branch: String,
    pub observation: super::defects::Observation,
}

fn earliest(response: &Response, delivery: Option<&Delivery>, pr: &str) -> Option<u64> {
    let Response::Recorded("approve", approved) = response else {
        return None;
    };
    let draft = match delivery {
        Some(Delivery::Draft { number, ms, .. }) if number.to_string() == pr => Some(*ms),
        None | Some(Delivery::Pushed) if pr == "-" => None,
        _ => return None,
    };
    Some((*approved).max(draft).unwrap_or_default())
}

fn entry<'a>(text: &'a str, id: &str) -> Option<&'a str> {
    let mut rows = text
        .lines()
        .filter(|row| row.split('\t').nth(1) == Some(id));
    let first = rows.next()?;
    // A withdrawal or conflicting replacement must not leave the original proof active.
    let sha = first.split('\t').nth(6)?;
    let unique = text
        .lines()
        .filter(|row| row.split('\t').nth(6) == Some(sha));
    rows.chain(unique).all(|row| row == first).then_some(first)
}

pub(super) fn record<'a>(text: &'a str, id: &str) -> Option<[&'a str; 6]> {
    let fields = entry(text, id)?.split('\t').collect::<Vec<_>>();
    let ["merged", _, hash, repo, branch, pr, sha, time] = fields.as_slice() else {
        return None;
    };
    Some([hash, repo, branch, pr, sha, time])
}

fn bound(report: &str, hash: &str, repo: &str, branch: &str) -> Option<()> {
    if project::sha256(report.as_bytes()).ok()? != hash
        || field(report, "repository").ok()? != repo
        || field(report, "branch").ok()? != branch
    {
        return None;
    }
    branch
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"._/-".contains(&b))
        .then_some(())
}

fn date(time: &str, response: &Response, delivery: Option<&Delivery>, pr: &str) -> Option<u64> {
    let ms = timestamp(time)?;
    let minimum = earliest(response, delivery, pr)?.max(1);
    if !(minimum..=utc_ms()?).contains(&ms) {
        return None;
    }
    Some(ms)
}

pub(super) fn confirmed(
    root: &Path,
    id: &str,
    report: &str,
    response: &Response,
    delivery: Option<&Delivery>,
) -> Option<Integration> {
    let text = super::project_record(root, "integrations.tsv")?;
    let [hash, repo, branch, pr, sha, time] = record(&text, id)?;
    bound(report, hash, repo, branch)?;
    let ms = date(time, response, delivery, pr)?;
    let dir = run_dir(root, id).ok()?;
    delivery::integration::verify(root, &dir, report, sha).ok()?;
    Some(Integration {
        sha: sha.to_string(),
        ms,
        branch: branch.to_string(),
        observation: Default::default(),
    })
}
