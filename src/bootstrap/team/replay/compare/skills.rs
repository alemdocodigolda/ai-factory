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
    matched(a, b, wa, wb)?;
    describe(role, id, one(a)?, one(b)?)
}

fn matched(a: &Rows, b: &Rows, wa: &Worker, wb: &Worker) -> Result<()> {
    if wa != wb || wa.model.is_none() {
        return Err("worker_or_model");
    }
    if a.len() != b.len()
        || a.iter()
            .any(|(key, trial)| trial.counterpart(key, b).is_none())
    {
        return Err("unmatched");
    }
    Ok(())
}

fn current_skill(role: &str, id: &str) -> Result<String> {
    skill::Skill::current(role, id)
        .map(|item| item.key())
        .map_err(|_| "invalid_skill")
}

fn exact(role: &str, id: &str, proposed: &str, left: &str, right: &str) -> Result<()> {
    let expected = format!("{id} {} {proposed}", crate::bootstrap::skills::VERSION);
    if left != current_skill(role, id)? || right != expected {
        return Err("unexpected_skill");
    }
    Ok(())
}

fn describe(role: &str, id: &str, old: &str, new: &str) -> Result<()> {
    let current = current_skill(role, id)?;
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

pub(in crate::bootstrap::team) fn reflect(
    role: &str,
    id: &str,
    case: &str,
    proposed: &str,
    left: &Path,
    right: &Path,
) -> Result<()> {
    let mut ids = BTreeSet::new();
    let (a, wa, source) = input::read(left, "left", role, &mut ids)?;
    let (b, wb, other) = input::read(right, "right", role, &mut ids)?;
    if source != other || !a.keys().any(|k| k.case == case) {
        return Err("unmatched");
    }
    matched(&a, &b, &wa, &wb)?;
    exact(role, id, proposed, one(&a)?, one(&b)?)?;
    println!("origin={source}_declared\nhuman_acceptance=not_assessed");
    paired(&a, &b, &wa, &wb).map(|_| ())
}
