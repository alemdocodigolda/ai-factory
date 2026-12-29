use super::super::{
    Files, MAX_GOAL_BYTES, Profile, dispatch::plain_note, evidence::require, scope,
};
use std::{
    io::{self, Error},
    path::{Path, PathBuf},
};

pub(super) const MAX_PARTS: usize = 8;

/// Parts and criteria are numbered from 01.
pub(super) fn number(index: usize) -> String {
    format!("{:02}", index + 1)
}

pub(super) struct Plan {
    pub(super) task: Task,
    pub(super) parts: Vec<Part>,
}

/// The lines before the first part: the whole change, how it is judged and its test.
pub(super) struct Task {
    goal: String,
    criteria: Vec<String>,
    pub(super) test: String,
}

impl Task {
    pub(super) fn parse(lines: &[&str]) -> io::Result<Self> {
        let mut fields = Fields::read(lines)?;
        Ok(Self {
            goal: fields.one("goal")?,
            test: fields.one("test")?,
            criteria: criteria(fields)?,
        })
    }

    pub(super) fn goal(&self) -> String {
        format!("{}\n{}", self.goal, self.criteria.join("\n"))
    }
}

pub(super) struct Part {
    goal: String,
    pub(super) covers: Vec<usize>,
    after: Vec<usize>,
    pub(super) edit: Vec<String>,
    pub(super) create: Vec<String>,
    pub(super) read: Vec<String>,
    pub(super) test: String,
    contract: String,
}

struct Fields<'a>(Vec<(&'a str, &'a str)>);

impl<'a> Fields<'a> {
    fn read(lines: &[&'a str]) -> io::Result<Self> {
        let rows = lines.iter().filter(|line| !line.is_empty());
        rows.map(|line| {
            line.split_once('=')
                .filter(|(_, value)| plain_note(value).is_some())
                .ok_or(Error::other("Use campo=valor, um por linha."))
        })
        .collect::<io::Result<_>>()
        .map(Self)
    }

    fn many(&mut self, key: &str) -> Vec<String> {
        let (found, rest) = self.0.drain(..).partition(|(name, _)| *name == key);
        self.0 = rest;
        let found: Vec<(&str, &str)> = found;
        found.into_iter().map(|(_, value)| value.into()).collect()
    }

    fn one(&mut self, key: &str) -> io::Result<String> {
        let mut values = self.many(key);
        match (values.pop(), values.pop()) {
            (Some(value), None) => Ok(value),
            _ => Err(Error::other(format!("Indique {key}= uma única vez."))),
        }
    }

    fn end(self) -> io::Result<()> {
        match self.0.first() {
            None => Ok(()),
            Some((key, _)) => Err(Error::other(format!("Campo inesperado: {key}"))),
        }
    }
}

// References such as `CA-01,CA-02` or `01,02` to earlier entries, without repetition.
fn references(text: &str, prefix: &str, limit: usize) -> io::Result<Vec<usize>> {
    let mut found = Vec::new();
    for item in text.split(',') {
        let index = (0..limit)
            .find(|i| item == format!("{prefix}{}", number(*i)))
            .ok_or(Error::other(format!("Referência inválida: {item}")))?;
        require(!found.contains(&index), "Referência repetida.")?;
        found.push(index);
    }
    Ok(found)
}

fn dependencies(after: &[String], index: usize) -> io::Result<Vec<usize>> {
    if after.is_empty() {
        return Ok(Vec::new());
    }
    references(&after.join(","), "", index)
}

impl Part {
    fn read(lines: &[&str], index: usize, criteria: usize) -> io::Result<Self> {
        let mut fields = Self::fields(lines, index)?;
        let part = Self {
            goal: fields.one("goal")?,
            covers: references(&fields.one("covers")?, "CA-", criteria)?,
            after: dependencies(&fields.many("after"), index)?,
            edit: fields.many("edit"),
            create: fields.many("create"),
            read: fields.many("read"),
            test: fields.one("test")?,
            contract: fields.one("contract")?,
        };
        fields.end()?;
        Ok(part)
    }

    fn fields<'a>(lines: &[&'a str], index: usize) -> io::Result<Fields<'a>> {
        let title = format!("PART {}", number(index));
        let (header, body) = lines.split_first().ok_or(Error::other("Parte vazia."))?;
        require(*header == title, "Numere as partes a partir de PART 01.")?;
        let fields = Fields::read(body)?;
        let edits = fields.0.iter().any(|(key, _)| *key == "edit");
        require(edits, "Cada parte edita um ficheiro.")?;
        Ok(fields)
    }

    /// Check the paths against the project as the earlier parts leave it.
    fn scope(&self, profile: Profile, files: &Files, earlier: &[Self]) -> io::Result<()> {
        for name in self.edit.iter().chain(&self.read) {
            let creator = earlier.iter().position(|part| part.create.contains(name));
            require(
                creator.is_none_or(|index| self.after.contains(&index)),
                "Falta em after= a parte que cria um dos ficheiros.",
            )?;
        }
        self.select(profile, files)
            .map(|_| ())
            .map_err(|_| Error::other("Caminhos inválidos ou mais de 32 KiB de código numa parte."))
    }

    /// The files this part adds, still empty.
    pub(super) fn placeholders(&self) -> impl Iterator<Item = (PathBuf, String)> {
        let created = self.create.iter();
        created.map(|name| (name.into(), String::new()))
    }

    /// The files this part may change, then the ones it only reads.
    pub(super) fn select(&self, profile: Profile, files: &Files) -> io::Result<(Files, Files)> {
        let names = |list: &[String]| -> Vec<String> { list.to_vec() };
        let known = [names(&self.edit), names(&self.read)].concat();
        let known = known.iter().map(String::as_str).collect::<Vec<_>>();
        let new = self.create.iter().map(String::as_str).collect::<Vec<_>>();
        let all = profile.scope(files, &known, &new)?;
        Ok(all
            .into_iter()
            .partition(|(path, _)| !self.read.iter().any(|name| Path::new(name) == path)))
    }
}

impl Plan {
    pub(super) fn parse(text: &str) -> io::Result<Self> {
        let lines = text.lines().collect::<Vec<_>>();
        let starts = (0..lines.len()).filter(|i| lines[*i].starts_with("PART "));
        let mut bounds = starts.collect::<Vec<_>>();
        require(
            (1..=MAX_PARTS).contains(&bounds.len()),
            "Use entre uma e oito partes.",
        )?;
        let task = Task::parse(&lines[..bounds[0]])?;
        bounds.push(lines.len());
        let criteria = task.criteria.len();
        let parts = bounds
            .windows(2)
            .enumerate()
            .map(|(i, range)| Part::read(&lines[range[0]..range[1]], i, criteria))
            .collect::<io::Result<Vec<_>>>()?;
        require(
            (0..criteria).all(|i| parts.iter().any(|part| part.covers.contains(&i))),
            "Cada critério precisa de uma parte.",
        )?;
        Ok(Self { task, parts })
    }

    pub(super) fn validate(&self, profile: Profile, base: &Files) -> io::Result<()> {
        let mut files = base.clone();
        for (index, part) in self.parts.iter().enumerate() {
            part.scope(profile, &files, &self.parts[..index])?;
            files.extend(part.placeholders());
        }
        Ok(())
    }

    /// What every worker of a part receives. Notes from other workers never pass through here.
    pub(super) fn part_goal(&self, index: usize) -> String {
        let part = &self.parts[index];
        let mut text = format!(
            "{}\nThis is part {} of {} of a larger change: {}\n",
            part.goal,
            index + 1,
            self.parts.len(),
            self.task.goal
        );
        for criterion in &part.covers {
            text.push_str(&self.task.criteria[*criterion]);
            text.push('\n');
        }
        for earlier in &part.after {
            let contract = &self.parts[*earlier].contract;
            text.push_str(&format!("An earlier part guarantees: {contract}\n"));
        }
        text.push_str(&format!("This part must guarantee: {}", part.contract));
        text
    }

    /// What the parts promise together, for the worker that writes the last test.
    pub(super) fn contracts(&self) -> String {
        let parts = self.parts.iter();
        parts
            .map(|part| format!("A part of the change guarantees: {}\n", part.contract))
            .collect()
    }
}

fn criteria(mut fields: Fields<'_>) -> io::Result<Vec<String>> {
    let mut found = Vec::new();
    while !fields.0.is_empty() {
        let key = format!("CA-{}", number(found.len()));
        let text = fields.one(&key)?;
        found.push(format!("{key}: {text}"));
    }
    require(!found.is_empty(), "Indique CA-01= com o primeiro critério.")?;
    let size: usize = found.iter().map(String::len).sum();
    require(size <= MAX_GOAL_BYTES, "Critérios com mais de 2000 bytes.")?;
    Ok(found)
}

pub(super) fn reference(files: &Files) -> String {
    if files.is_empty() {
        return String::new();
    }
    format!("Read only, do not edit:\n{}", scope::context(files))
}
