use super::project::{self, Files};
use std::{
    fs,
    io::{self, Error, Write},
    path::Path,
    process::Command,
};

pub fn diff(dir: &Path, base: &Files, files: &Files) -> io::Result<String> {
    let mut patch = String::new();
    for (path, text) in files {
        if base.get(path) == Some(text) {
            continue;
        }
        let file = path.display();
        let before = format!("base/{file}");
        let label = if !base.contains_key(path) {
            "/dev/null".into()
        } else {
            format!("a/{file}")
        };
        let out = Command::new("/usr/bin/diff")
            .current_dir(dir)
            .args([
                "-u",
                "-N",
                "-L",
                &label,
                "-L",
                &format!("b/{file}"),
                &before,
                &format!("candidate/{file}"),
            ])
            .output()?;
        if out.status.code() != Some(1) {
            return Err(Error::other("Diferença incompleta"));
        }
        patch.push_str(&String::from_utf8(out.stdout).map_err(Error::other)?);
    }
    Ok(patch)
}

pub fn finish(
    root: &Path,
    dir: &Path,
    base: &Files,
    files: &Files,
    report: &mut fs::File,
) -> io::Result<()> {
    if project::snapshot(root)? != *base || project::snapshot(&dir.join("candidate"))? != *files {
        return Err(Error::other("O código mudou durante a avaliação"));
    }
    let patch = diff(dir, base, files)?;
    publish(dir, files, report, &patch)
}

pub(super) fn publish(
    dir: &Path,
    files: &Files,
    report: &mut fs::File,
    patch: &str,
) -> io::Result<()> {
    fs::File::create_new(dir.join("change.patch"))?.write_all(patch.as_bytes())?;
    writeln!(report, "candidate_sha256={}", project::digest(files)?)?;
    writeln!(
        report,
        "patch_sha256={}",
        project::sha256(patch.as_bytes())?
    )?;
    println!("{patch}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{process::Temp, tests::fixture};
    use super::*;

    #[test]
    fn refuses_original_drift_before_publishing_the_first_patch() {
        let tmp = Temp::new().unwrap();
        let root = tmp.path.join("root");
        let base = fixture(&root);
        let dir = project::create_run(&root).unwrap();
        let mut files = base.clone();
        files.insert("src/main.rs".into(), "new".into());
        project::save(&dir.join("base"), &base).unwrap();
        project::save(&dir.join("candidate"), &files).unwrap();
        let mut report = fs::File::create_new(dir.join("report.txt")).unwrap();
        fs::write(root.join("src/main.rs"), "local edit").unwrap();
        assert!(finish(&root, &dir, &base, &files, &mut report).is_err());
        assert!(!dir.join("change.patch").exists());
    }
}
