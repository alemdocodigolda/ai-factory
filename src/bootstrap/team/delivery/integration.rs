use super::{Files, changes, field, gates, github, require, snapshots, verified_patch};
use std::{
    io::{self, Error},
    path::Path,
    process::Command,
};

const INVALID: &str = "Integração por confirmar";

// Only local object and ref reads. Do not fetch missing objects from a partial clone.
fn git(root: &Path, args: &[&str], input: &[u8]) -> io::Result<String> {
    github::invoke(
        Command::new("/usr/bin/git")
            .current_dir(root)
            .env_clear()
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_ALLOW_PROTOCOL", "")
            .env("GIT_NO_LAZY_FETCH", "1")
            .args([
                "--no-optional-locks",
                "--no-replace-objects",
                "-c",
                "core.fsmonitor=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args),
        input,
    )
}

fn target(root: &Path, repo: &str, branch: &str) -> io::Result<String> {
    let origin = git(
        root,
        &[
            "config",
            "--local",
            "--no-includes",
            "--get-all",
            "remote.origin.url",
        ],
        b"",
    )?;
    require(github::repository(&origin) == Some(repo), INVALID)?;
    let name = format!("refs/heads/{branch}");
    git(root, &["check-ref-format", &name], b"")?;
    git(root, &["rev-parse", "--verify", &name], b"")
}

fn history(root: &Path, tip: &str, sha: &str, base: &str) -> io::Result<()> {
    require(github::valid_revision(sha), INVALID)?;
    // A commit reachable only through a side parent is not the integration event.
    let count = git(
        root,
        &[
            "rev-list",
            "--count",
            "--first-parent",
            &format!("{sha}..{tip}"),
        ],
        b"",
    )?;
    let actual = git(
        root,
        &["rev-parse", "--verify", &format!("{tip}~{count}")],
        b"",
    )?;
    require(actual == sha, INVALID)?;
    git(
        root,
        &["merge-base", "--is-ancestor", base, &format!("{sha}^1")],
        b"",
    )?;
    Ok(())
}

fn expected(
    root: &Path,
    revision: &str,
    name: &str,
    base: &Files,
    candidate: &Files,
) -> io::Result<String> {
    let file = Path::new(name);
    let blob = |text: &str| git(root, &["hash-object", "--stdin"], text.as_bytes());
    let from = blob(&base[file])?;
    let to = blob(&candidate[file])?;
    let entry = git(root, &["ls-tree", revision, "--", name], b"")?;
    let mode = entry
        .strip_suffix(&format!(" blob {from}\t{name}"))
        .ok_or(Error::other(INVALID))?;
    require(matches!(mode, "100644" | "100755"), INVALID)?;
    Ok(format!(":{mode} {mode} {from} {to} M\0{name}\0"))
}

fn reviewed_change(root: &Path, dir: &Path, report: &str, revision: &str) -> io::Result<String> {
    let (base, candidate) = snapshots(dir, report, gates(report)?)?;
    verified_patch(dir, report, &base, &candidate)?;
    let mut delta = String::new();
    for name in changes(&base, &candidate, report)? {
        delta += &expected(root, revision, &name, &base, &candidate)?;
    }
    Ok(delta)
}

// A squash or rebase is unambiguous only when the complete first-parent change matches.
pub(in crate::bootstrap::team) fn verify(
    root: &Path,
    dir: &Path,
    report: &str,
    sha: &str,
) -> io::Result<()> {
    let revision = field(report, "revision")?;
    let tip = target(root, field(report, "repository")?, field(report, "branch")?)?;
    history(root, &tip, sha, revision)?;
    let delta = reviewed_change(root, dir, report, revision)?;
    let raw = git(
        root,
        &[
            "diff-tree",
            "--no-commit-id",
            "-r",
            "--no-renames",
            "--no-abbrev",
            "--no-ext-diff",
            "--no-textconv",
            "--ignore-submodules=none",
            "-z",
            &format!("{sha}^1"),
            sha,
            "--",
        ],
        b"",
    )?;
    require(raw == delta, INVALID)
}
