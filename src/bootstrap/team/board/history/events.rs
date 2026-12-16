use crate::bootstrap::team::{
    evidence::{read_local, require, valid_digest, validate_id},
    stages::{reader::Record, usage::number},
};
use std::{
    io::{self, Error},
    path::Path,
};

const INVALID: &str = "Histórico inválido";
const LAST_UTC_MS: u64 = 253_402_300_799_999; // 9999-12-31T23:59:59.999Z

pub(in super::super) fn timestamp(value: &str) -> Option<u64> {
    number(value).filter(|&ms| ms <= LAST_UTC_MS)
}

pub(super) struct Events {
    pub(super) stamps: Vec<(u64, u64)>,
    pub(super) task: String,
    pub(super) output: Option<String>,
}

fn header(line: &str, project: &str, phase: &str, attempt: &str, plan: &str) -> io::Result<String> {
    let fields = line.split('\t').collect::<Vec<_>>();
    let ["v1", owner, task, kind, id, parent] = fields.as_slice() else {
        return Err(Error::other(INVALID));
    };
    require(
        (*owner, *kind, *id, *parent) == (project, phase, attempt, plan),
        INVALID,
    )?;
    require(valid_digest(task) && valid_digest(owner), INVALID)?;
    Ok((*task).into())
}

fn successful(phase: &str, record: &Record) -> bool {
    let expected: &[&str] = match phase {
        "plan" => &["product", "architect"],
        "qa" => &["qa"],
        _ => return false,
    };
    record
        .rows
        .iter()
        .map(|row| (row.role, row.outcome))
        .eq(expected.iter().map(|&role| (role, "ok")))
}

impl Events {
    fn event<'a>(&mut self, line: &'a str, expected: &str) -> io::Result<&'a str> {
        let fields = line.split('\t').collect::<Vec<_>>();
        let [seq, utc, kind, label] = fields.as_slice() else {
            return Err(Error::other(INVALID));
        };
        let seq = number(seq).ok_or(Error::other(INVALID))?;
        let utc = timestamp(utc).ok_or(Error::other(INVALID))?;
        let previous = self.stamps.last().map_or(0, |stamp| stamp.0);
        require(seq > previous && *kind == expected, INVALID)?;
        self.stamps.push((seq, utc));
        Ok(label)
    }

    fn expect(
        &mut self,
        lines: &mut std::str::Lines<'_>,
        kind: &str,
        label: &str,
    ) -> io::Result<()> {
        let line = lines.next().ok_or(Error::other(INVALID))?;
        require(self.event(line, kind)? == label, INVALID)
    }

    fn stages(&mut self, lines: &mut std::str::Lines<'_>, record: &Record) -> io::Result<()> {
        self.expect(lines, "start", "-")?;
        for row in &record.rows {
            let label = row.label();
            if row.outcome == "skipped" {
                self.expect(lines, "skip", label)?;
                continue;
            }
            self.expect(lines, "begin", label)?;
            if row.outcome != "incomplete" {
                self.expect(lines, "end", label)?;
            }
        }
        Ok(())
    }
}

pub(super) fn directory<'a>(phase: &str, id: &'a str, record: &'a Record) -> &'a str {
    if phase == "qa" {
        record.plan.as_deref().unwrap_or("-")
    } else {
        id
    }
}

pub(super) fn read(
    root: &Path,
    dir: &str,
    project: &str,
    phase: &str,
    attempt: &str,
    record: &Record,
) -> io::Result<Events> {
    validate_id(attempt)?;
    let plan = record.plan.as_deref().unwrap_or("-");
    require(dir == directory(phase, attempt, record), INVALID)?;
    let (text, _) = read_local(root, dir, &format!("history-{attempt}.tsv"))?;
    require(text.ends_with('\n'), INVALID)?;
    let mut lines = text.lines();
    let task = header(
        lines.next().unwrap_or_default(),
        project,
        phase,
        attempt,
        plan,
    )?;
    parse(lines, task, phase, record)
}

fn parse(
    mut lines: std::str::Lines<'_>,
    task: String,
    phase: &str,
    record: &Record,
) -> io::Result<Events> {
    let mut events = Events {
        stamps: Vec::new(),
        task,
        output: None,
    };
    events.stages(&mut lines, record)?;
    if let Some(line) = lines.next() {
        let digest = events.event(line, "output")?;
        require(
            successful(phase, record) && valid_digest(digest) && lines.next().is_none(),
            INVALID,
        )?;
        events.output = Some(digest.into());
    }
    Ok(events)
}

#[cfg(test)]
mod tests;
