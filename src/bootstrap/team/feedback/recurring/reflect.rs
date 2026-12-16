//! Only explicitly linked observations can contribute. Keep feedback text and task IDs local.
use super::{Attempt, Groups, evidence, improve, notes, read_report, require, select};
use crate::bootstrap::{
    catalogue::inputs::{CASES, Input},
    skills::{self, VERSION},
    team::{board, evidence::private_record, feedback::cases, plan, roles, scope, skill_evidence},
};
use std::{
    io::{self, Error},
    path::Path,
};

const INVALID: &str = "reflect_evidence";

pub(in crate::bootstrap::team) struct Revision {
    pub case: Input<'static>,
    pub skill: String,
    pub proposed: String,
    pub summary: String,
    pub evidence: String,
    pub hash: String,
}

fn approved(
    root: &Path,
    run: &str,
    digest: &str,
    note: &str,
    case: Input<'_>,
) -> io::Result<super::Note> {
    let (dir, scope, report) = select(root, run, digest)?;
    let (_, issue) = board::task_key(&report, run);
    require(issue.is_some(), INVALID)?;
    require(
        crate::bootstrap::team::evidence::valid_digest(note),
        INVALID,
    )?;
    cases::linked(&dir, note, case)?;
    notes(&dir, &scope)?
        .into_iter()
        .find(|n| n.id == note && n.differs)
        .ok_or(Error::other(INVALID))
}

fn observe(
    root: &Path,
    row: &str,
    case: Input<'_>,
    skill: &str,
    groups: &mut Groups,
) -> io::Result<()> {
    let fields = row.split('\t').collect::<Vec<_>>();
    let [run, hash, id] = fields.as_slice() else {
        return Err(Error::other(INVALID));
    };
    let note = approved(root, run, hash, id, case)?;
    let (text, modified) = read_report(root, run)?;
    require(super::sha256(text.as_bytes())? == *hash, INVALID)?;
    let (profile, trace) = evidence(root, run, &text, modified)?;
    require(
        (profile.as_str(), note.labels.role.as_deref()) == (case.profile, Some(case.role)),
        INVALID,
    )?;
    skill_evidence::sent(root, run, case.role, skill)?;
    Attempt::new(run, &text, profile, None)?.collect(groups, trace, vec![note]);
    Ok(())
}

fn recurrence(
    root: &Path,
    text: &str,
    case: Input<'_>,
    skill: &str,
) -> io::Result<(super::Group, super::Evidence)> {
    let mut groups = Groups::new();
    for row in text.lines() {
        observe(root, row, case, skill, &mut groups)?;
    }
    groups.retain(|group, _| group.category != "stop");
    require(groups.len() == 1, INVALID)?;
    let (group, proof) = groups.pop_first().ok_or(Error::other(INVALID))?;
    require(improve::recurring(&group, &proof), INVALID)?;
    Ok((group, proof))
}

fn revision(role: &str, skill: &str, addition: &str) -> io::Result<(String, String)> {
    let item = skills::effective(role, skill).map_err(Error::other)?;
    let revised = format!("{}\n{addition}", item.text);
    let config = roles::template("full").ok_or(Error::other(INVALID))?;
    let mut member = plan::member(scope::team(&config)?, role)?;
    member.replay_skills(skill, VERSION, &revised)?;
    Ok((item.digest, skills::sha256(&revised).map_err(Error::other)?))
}

pub(in crate::bootstrap::team) fn draft(
    root: &Path,
    role: &str,
    skill: &str,
    example: &str,
    path: &Path,
) -> io::Result<Revision> {
    let case = *CASES
        .iter()
        .find(|case| case.id == example && case.role == role)
        .ok_or(Error::other(INVALID))?;
    let raw = private_record(path)?;
    let unique = raw.lines().collect::<std::collections::BTreeSet<_>>();
    let rows = format!("{}\n", unique.into_iter().collect::<Vec<_>>().join("\n"));
    let (group, proof) = recurrence(root, &rows, case, skill)?;
    let addition = improve::proposal(&group)?;
    let (active, proposed) = revision(role, skill, &addition)?;
    let summary = format!(
        "role={role} skill={skill} version={VERSION}\nold_sha256={}\nnew_sha256={proposed}\nreason={}\nregression={} version={}\nexample={}\naddition={addition}\n",
        active,
        super::header(&group, &proof),
        case.id,
        case.version,
        case.goal
    );
    let evidence = skills::sha256(&rows).map_err(Error::other)?;
    let hash = skills::sha256(&format!("factory-reflect-v1\0{summary}\0{evidence}"))
        .map_err(Error::other)?;
    Ok(Revision {
        case,
        skill: skill.into(),
        proposed,
        summary,
        evidence,
        hash,
    })
}
