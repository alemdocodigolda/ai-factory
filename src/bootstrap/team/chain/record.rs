//! What a chain keeps on disk: one copy of the project per part and the runs made on each.
use super::super::{
    Files, Profile, board,
    evidence::{field, read_report, require},
    project,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// The accumulated project before a part. A finished copy is checked and never rewritten.
pub(super) fn step(
    dir: &Path,
    profile: Profile,
    index: usize,
    files: &Files,
) -> io::Result<PathBuf> {
    let path = dir.join(format!("{index:02}"));
    if !path.exists() {
        let partial = dir.join("partial");
        if partial.exists() {
            fs::remove_dir_all(&partial)?;
        }
        project::save(&partial, files)?;
        fs::rename(&partial, &path)?;
    }
    require(
        profile.snapshot(&path)? == *files,
        "A cópia acumulada mudou. Prepare um plano novo.",
    )?;
    Ok(path)
}

pub(super) fn reports(root: &Path) -> io::Result<Vec<(PathBuf, String)>> {
    if !root.join(".factory").exists() {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for id in board::ids(root)? {
        match read_report(root, &id) {
            Ok((text, _)) => found.push((root.join(".factory").join(id), text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(found)
}

// The report names a worker before calling it, so an interrupted call counts as spent.
pub(super) fn spent(root: &Path, ours: impl Fn(&str) -> bool) -> io::Result<usize> {
    let called = |text: &str| text.lines().any(|line| line.starts_with("dispatch="));
    let reports = reports(root)?;
    Ok(reports.iter().filter(|(_, s)| ours(s) && called(s)).count())
}

/// Find a finished run that still matches this exact input, test and result.
pub(super) fn accepted(
    root: &Path,
    profile: Profile,
    base: &Files,
    test: &str,
) -> io::Result<Option<Files>> {
    let input = [
        ("base_sha256", project::digest(base)?),
        ("acceptance_sha256", project::sha256(test.as_bytes())?),
    ];
    let same = |text: &str| {
        let mut input = input.iter();
        input.all(|(key, digest)| field(text, key).is_ok_and(|value| value == digest))
    };
    for (dir, text) in reports(root)?.iter().filter(|(_, text)| same(text)) {
        match text.lines().last() {
            Some("state=already_satisfied") => return Ok(Some(base.clone())),
            Some("state=review_required") => return result(dir, text, profile).map(Some),
            _ => {}
        }
    }
    Ok(None)
}

fn result(dir: &Path, text: &str, profile: Profile) -> io::Result<Files> {
    let files = profile.snapshot(&dir.join("candidate"))?;
    let digest = project::digest(&files)?;
    require(
        field(text, "review")? == "approved" && field(text, "candidate_sha256")? == digest,
        "O registo de uma parte mudou. Prepare um plano novo.",
    )?;
    Ok(files)
}
