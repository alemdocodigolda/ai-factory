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
    fs::write(dir.join("change.patch"), &patch)?;
    writeln!(report, "candidate_sha256={}", project::digest(files)?)?;
    writeln!(
        report,
        "patch_sha256={}",
        project::sha256(patch.as_bytes())?
    )?;
    println!("{patch}");
    Ok(())
}
