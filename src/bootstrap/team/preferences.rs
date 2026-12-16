//! Only profiles named by the operator can affect a supervised stage.
use super::{
    Config, Member,
    discover::skill,
    evidence::{REVIEW_LIMIT, private_review, require, valid_digest},
    project,
    roles::ROLES,
    stages::clock::project_id,
};
use crate::bootstrap::skills;
use std::{
    ffi::OsString,
    fs::File,
    io::{self, Error, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

const INVALID: &str = "invalid_skill";

pub(super) struct Decision {
    pub role: String,
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub source: &'static str,
}

impl Decision {
    pub(super) fn parse(flag: &str, value: &str, source: &'static str) -> io::Result<Self> {
        let (role, id) = value.split_once('=').ok_or(Error::other(INVALID))?;
        let enabled = match flag {
            "--skill" => true,
            "--without-skill" => false,
            _ => return Err(Error::other(INVALID)),
        };
        Ok(Self {
            role: role.into(),
            id: id.into(),
            name: String::new(),
            enabled,
            source,
        })
    }

    fn resolve(&self, root: &Path) -> io::Result<String> {
        require(ROLES.iter().any(|r| r.id == self.role), INVALID)?;
        if let Some(key) = self.id.strip_prefix("project/") {
            return Ok(skill::approved(root, key)
                .map_err(|_| Error::other(INVALID))?
                .0);
        }
        skills::portable(&self.role, &self.id).map_err(Error::other)?;
        Ok(self.id.clone())
    }
}

// One decision per role and ID at each level. Two receipts for one name are ambiguous.
fn check(root: &Path, rows: &mut [Decision]) -> io::Result<()> {
    let mut names = std::collections::BTreeMap::new();
    let mut seen = std::collections::BTreeMap::new();
    for row in rows {
        row.name = row.resolve(root)?;
        if let Some(id) = names.insert((&row.role, &row.name), &row.id) {
            require(id == &row.id, INVALID)?;
        }
        if let Some(on) = seen.insert((&row.role, &row.id, row.source), row.enabled) {
            require(
                on == row.enabled && !row.id.starts_with("project/"),
                INVALID,
            )?;
        }
    }
    Ok(())
}

fn digest(root: &Path, data: &str) -> io::Result<String> {
    let project = project_id(root)?;
    let catalogue = skills::CATALOGUE_SHA256;
    skills::sha256(&format!(
        "skill-preferences-v1\0{project}\0{catalogue}\0{data}"
    ))
    .map_err(Error::other)
}

fn team(args: &[OsString]) -> io::Result<(Vec<Member>, &[OsString])> {
    let (members, pairs) = if let [flag, value, rest @ ..] = args
        && matches!(flag.to_str(), Some("--team" | "--preset"))
    {
        let config = Config::parse(flag, value).ok_or(Error::other(INVALID))?;
        (config.members()?, rest)
    } else {
        (Vec::new(), args)
    };
    require(!pairs.is_empty(), INVALID)?;
    Ok((members, pairs))
}

fn accepts(members: &[Member], row: &Decision) -> bool {
    members.iter().any(|m| m.role.id == row.role)
}

fn describe(root: &Path, args: &[OsString]) -> io::Result<(String, Vec<Decision>)> {
    let (members, pairs) = team(args)?;
    let scope = members
        .first()
        .map_or("project", |m| m.team_sha256.as_str());
    let mut data = format!("{scope}\n");
    let mut rows = Vec::new();
    for pair in pairs.chunks(2) {
        let [flag, value] = pair else {
            return Err(Error::other(INVALID));
        };
        let flag = flag.to_str().ok_or(Error::other(INVALID))?;
        let value = value.to_str().ok_or(Error::other(INVALID))?;
        let row = Decision::parse(flag, value, "review")?;
        require(members.is_empty() || accepts(&members, &row), INVALID)?;
        rows.push(row);
        data.push_str(&format!("{flag}\t{value}\n"));
    }
    check(root, &mut rows)?;
    Ok((data, rows))
}

fn describe_choices(data: &str, rows: &[Decision]) {
    println!("scope={}", data.lines().next().unwrap_or_default());
    for row in rows {
        println!(
            "skill={} role={} enabled={}",
            row.name, row.role, row.enabled
        );
    }
}

pub(super) fn review(root: &Path, args: &[OsString]) -> io::Result<()> {
    let (args, approval) = match args {
        [rest @ .., flag, digest] if flag == "--approve" => (rest, Some(digest)),
        _ => (args, None),
    };
    let (data, rows) = describe(root, args)?;
    require(data.len() <= REVIEW_LIMIT, INVALID)?;
    let id = digest(root, &data)?;
    let Some(approval) = approval else {
        describe_choices(&data, &rows);
        println!("review_sha256={id}");
        return Ok(());
    };
    require(approval == id.as_str(), INVALID)?;
    save(root, &id, &data)
}

fn save(root: &Path, id: &str, data: &str) -> io::Result<()> {
    let file = project::factory_dir(root)?.join(format!("preferences-{id}.txt"));
    File::options()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(file)?
        .write_all(data.as_bytes())?;
    println!("preferences_sha256={id}");
    Ok(())
}

fn read(root: &Path, id: &str) -> io::Result<String> {
    require(valid_digest(id), INVALID)?;
    let dir = root.join(".factory");
    require(dir.symlink_metadata()?.is_dir(), INVALID)?;
    let path = dir.join(format!("preferences-{id}.txt"));
    let data = private_review(&path)?;
    require(digest(root, &data)? == id, INVALID)?;
    Ok(data)
}

fn extend(rows: &str, source: &'static str, choices: &mut Vec<Decision>) -> io::Result<()> {
    for line in rows.lines() {
        let (flag, value) = line.split_once('\t').ok_or(Error::other(INVALID))?;
        choices.push(Decision::parse(flag, value, source)?);
    }
    Ok(())
}

fn scope<'a>(data: &'a str, team: &[Member]) -> io::Result<(&'static str, &'a str)> {
    let (scope, rows) = data.split_once('\n').ok_or(Error::other(INVALID))?;
    if scope == "project" {
        return Ok(("project", rows));
    }
    require(team.iter().all(|m| m.team_sha256 == scope), INVALID)?;
    Ok(("role", rows))
}

fn profiles(
    root: &Path,
    ids: &[&str],
    team: &[Member],
    choices: &mut Vec<Decision>,
) -> io::Result<()> {
    let mut scopes = std::collections::BTreeSet::new();
    let mut project = Vec::new();
    for &id in ids {
        let data = read(root, id)?;
        let (source, rows) = scope(&data, team)?;
        require(scopes.insert(source), INVALID)?;
        if source == "project" {
            extend(rows, source, &mut project)?;
        } else {
            extend(rows, source, choices)?;
        }
    }
    choices.extend(project);
    Ok(())
}

pub(super) fn load(
    root: &Path,
    ids: &[&str],
    team: &mut [Member],
    choices: &mut Vec<Decision>,
) -> io::Result<()> {
    require(choices.iter().all(|row| accepts(team, row)), INVALID)?;
    profiles(root, ids, team, choices)?;
    check(root, choices)?;
    for m in team {
        m.preferences
            .extend(ids.iter().map(|&id| (root.into(), id.into())));
    }
    Ok(())
}

impl Member {
    pub(super) fn recheck_skills(&self) -> io::Result<()> {
        for (root, id) in &self.preferences {
            read(root, id)?;
        }
        for (root, key) in &self.project_skills {
            skill::approved(root, key)?;
        }
        Ok(())
    }
}
