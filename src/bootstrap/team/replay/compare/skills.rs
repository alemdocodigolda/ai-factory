use super::{super::skill, *};

fn one(rows: &Rows) -> Result<&str> {
    let first = rows
        .values()
        .next()
        .and_then(|trial| trial.skill.as_deref())
        .ok_or("missing_skill")?;
    if rows
        .values()
        .any(|trial| trial.skill.as_deref() != Some(first))
    {
        return Err("mixed_skill");
    }
    if rows.values().any(|trial| trial.process == "inconclusive") {
        return Err("incomplete_process");
    }
    Ok(first)
}

pub(super) fn check(
    role: &str,
    id: &str,
    a: &Rows,
    b: &Rows,
    wa: &Worker,
    wb: &Worker,
) -> Result<()> {
    if wa != wb || wa.model.is_none() {
        return Err("worker_or_model");
    }
    if a.len() != b.len()
        || a.iter()
            .any(|(key, trial)| trial.counterpart(key, b).is_none())
    {
        return Err("unmatched");
    }
    describe(role, id, one(a)?, one(b)?)
}

fn describe(role: &str, id: &str, old: &str, new: &str) -> Result<()> {
    let current = skill::Skill::current(role, id)
        .map(|item| item.key())
        .map_err(|_| "invalid_skill")?;
    let (prior, left, before) = skill::identity(old).map_err(|_| "invalid_skill")?;
    let (_, right, after) = skill::identity(new).map_err(|_| "invalid_skill")?;
    if old == new || prior != id || new != current {
        return Err("unexpected_skill");
    }
    println!(
        "skill={id} left_version={left} left_sha256={before} right_version={right} right_sha256={after}"
    );
    Ok(())
}
