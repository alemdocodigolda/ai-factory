//! Shows the recorded state of one chain without calling workers or writing files.
use super::{plan, record, require};
use std::{ffi::OsStr, io, path::Path};

pub(super) fn show(root: &Path, digest: &OsStr) -> io::Result<()> {
    let digest = digest.to_str().unwrap_or_default();
    require(
        digest.len() == 64
            && digest
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
        "O digest do plano não é válido.",
    )?;
    let dir = root.join(".factory").join(format!("chain-{digest}"));
    require(dir.is_dir(), "Encadeamento desconhecido.")?;
    let mut total_calls = 0;
    for index in 0..plan::MAX_PARTS {
        total_calls += part(&dir, index)?;
    }
    let chain = format!("chain_sha256={digest}");
    let reports = record::reports(root)?;
    let ours = reports.iter().map(|(_, text)| text);
    let ours = ours.filter(|text| text.lines().any(|line| line == chain));
    total_calls += ours.map(|text| dispatches(text)).sum::<usize>();
    println!("total_calls={total_calls}");
    Ok(())
}

/// Print a part that has started and return the calls it has spent.
fn part(dir: &Path, index: usize) -> io::Result<usize> {
    let copy = dir.join(format!("{index:02}"));
    if !copy.join(".factory").is_dir() {
        return Ok(0);
    }
    let reports = record::reports(&copy)?;
    let calls = reports.iter().map(|(_, text)| dispatches(text)).sum();
    let done = reports.iter().any(|(_, text)| {
        matches!(
            text.lines().last(),
            Some("state=review_required" | "state=already_satisfied")
        )
    });
    let state = if done { "done" } else { "pending" };
    println!("part={} state={state} calls={calls}", plan::number(index));
    Ok(calls)
}

fn dispatches(text: &str) -> usize {
    text.lines()
        .filter(|line| line.starts_with("dispatch="))
        .count()
}
