//! Only the reviewed adaptation is archived. Comparison never sends this file.
use super::{Input, Run, attempt, private, project, require};
use crate::bootstrap::{
    skills::{VERSION, effective, portable},
    team::evidence::{field, validate_id},
};
use std::{
    io::{self, Error, Write},
    path::Path,
};

const INVALID: &str = "Evidência de skill inválida";

pub(super) struct Skill<'a> {
    id: &'a str,
    version: &'a str,
    text: String,
    digest: String,
}

impl<'a> Skill<'a> {
    pub(super) fn current(role: &str, id: &'a str) -> io::Result<Self> {
        let item = effective(role, id).map_err(Error::other)?;
        Ok(Self {
            id,
            version: VERSION,
            text: item.text,
            digest: item.digest,
        })
    }

    pub(super) fn key(&self) -> String {
        format!("{} {} {}", self.id, self.version, self.digest)
    }

    fn recorded(report: &str, role: &str, key: &'a str) -> io::Result<Self> {
        let (id, version, digest) = identity(key)?;
        portable(role, id).map_err(Error::other)?;
        let attempt = field(report, "attempt")?;
        validate_id(attempt)?;
        let path = Path::new("target/replays").join(attempt).join("skill.txt");
        let text = attempt::private(&path)?;
        require(!text.trim().is_empty(), INVALID)?;
        require(project::sha256(text.as_bytes())? == digest, INVALID)?;
        Ok(Self {
            id,
            version,
            text,
            digest: digest.into(),
        })
    }

    pub(super) fn snapshot(&self, dir: &Path, approved: bool) -> io::Result<()> {
        let path = dir.join("skill.txt");
        if approved {
            return require(attempt::private(&path)? == self.text, INVALID);
        }
        private(&path)?.write_all(self.text.as_bytes())
    }

    pub(super) fn apply(&self, run: &mut Run<'_>, role: &str) -> io::Result<()> {
        let member = run
            .members
            .iter_mut()
            .find(|m| m.role.id == role)
            .ok_or(Error::other(INVALID))?;
        member.replay_skills(self.id, self.version, &self.text)
    }
}

pub(super) fn identity(key: &str) -> io::Result<(&str, &str, &str)> {
    let fields = key.split(' ').collect::<Vec<_>>();
    let [id, version, digest] = fields.as_slice() else {
        return Err(Error::other(INVALID));
    };
    let number = version
        .strip_prefix('v')
        .and_then(|v| v.parse::<std::num::NonZeroU32>().ok())
        .ok_or(Error::other(INVALID))?;
    require(*version == format!("v{number}"), INVALID)?;
    Ok((id, version, digest))
}

pub(super) fn restore(report: &str, case: Input<'_>, run: &mut Run<'_>) -> io::Result<()> {
    if !report.lines().any(|line| line.starts_with("skill=")) {
        return Ok(());
    }
    let key = field(report, "skill")?;
    let (preview, _) = report
        .split_once("approval_sha256=")
        .ok_or(Error::other(INVALID))?;
    require(field(preview, "skill")? == key, INVALID)?;
    require(!report.contains("\nguidance_"), INVALID)?;
    Skill::recorded(report, case.role, key)?.apply(run, case.role)
}
