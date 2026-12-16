use super::super::{
    evidence::{read_local, require, validate_id},
    roles::ROLES,
};
use crate::bootstrap::agent_ids;
use std::{
    io::{self, Error},
    path::Path,
};

pub struct Record {
    pub plan: Option<String>,
    pub rows: Vec<Stage>,
    pub stop: Option<super::super::stops::Reason>,
}

pub struct Stage {
    pub name: &'static str,
    pub role: &'static str,
    pub adapter: &'static str,
    pub outcome: &'static str,
    pub elapsed_ms: Option<u64>,
}

impl Stage {
    pub fn label(&self) -> &'static str {
        if self.name == "worker" {
            self.role
        } else {
            self.name
        }
    }
}

fn header(line: &str, phase: &str, attempt: &str) -> io::Result<Option<String>> {
    validate_id(attempt)?;
    require(matches!(phase, "run" | "plan" | "qa"), "Fase inválida")?;
    let parts = line.split('\t').collect::<Vec<_>>();
    let ["v1", kind, id, plan] = parts.as_slice() else {
        return Err(Error::other("Cabeçalho inválido"));
    };
    require((*kind, *id) == (phase, attempt), "Tentativa diferente")?;
    if *plan == "-" && phase == "run" {
        return Ok(None);
    }
    validate_id(plan)?;
    require(phase != "plan" || *plan == attempt, "Plano diferente")?;
    Ok(Some((*plan).into()))
}

fn operation(line: &str) -> io::Result<(&'static str, &'static str, &'static str)> {
    let parts = line.split('\t').collect::<Vec<_>>();
    match parts.as_slice() {
        ["begin", "base", "-", "-"] => Ok(("base", "-", "-")),
        ["begin", "candidate", "-", "-"] => Ok(("candidate", "-", "-")),
        ["begin", "worker", role, adapter] => {
            let role = ROLES
                .iter()
                .find(|r| r.id == *role)
                .ok_or(Error::other("Função inválida"))?;
            let adapter = agent_ids()
                .find(|a| a == adapter)
                .ok_or(Error::other("Agente inválido"))?;
            Ok(("worker", role.id, adapter))
        }
        _ => Err(Error::other("Etapa inválida")),
    }
}

fn end(line: Option<&str>) -> io::Result<(&'static str, Option<u64>)> {
    let Some(line) = line else {
        return Ok(("incomplete", None));
    };
    let (result, elapsed) = line
        .rsplit_once('\t')
        .ok_or(Error::other("Etapa incompleta"))?;
    let outcome = match result {
        "end\tok" => "ok",
        "end\tfailed" => "failed",
        _ => return Err(Error::other("Resultado inválido")),
    };
    Ok((outcome, Some(elapsed.parse().map_err(Error::other)?)))
}

pub(in super::super) fn row(line: &str, lines: &mut std::str::Lines<'_>) -> io::Result<Stage> {
    let skipped = match line {
        "skip\tworkers" => Some("workers"),
        "skip\tcandidate" => Some("candidate"),
        _ => None,
    };
    if let Some(name) = skipped {
        return Ok(Stage {
            name,
            role: "-",
            adapter: "-",
            outcome: "skipped",
            elapsed_ms: None,
        });
    }
    let (name, role, adapter) = operation(line)?;
    let (outcome, elapsed_ms) = end(lines.next())?;
    Ok(Stage {
        name,
        role,
        adapter,
        outcome,
        elapsed_ms,
    })
}

fn terminal(
    rows: &[Stage],
    code: &str,
    tail: Option<&str>,
) -> io::Result<super::super::stops::Reason> {
    require(
        rows.last().is_some_and(|s| s.outcome == "failed") && tail.is_none(),
        "Paragem incoerente",
    )?;
    super::super::stops::reason(code).ok_or(Error::other("Causa inválida"))
}

pub fn parse(text: &str, phase: &str, attempt: &str) -> io::Result<Record> {
    require(text.ends_with('\n'), "Etapas truncadas")?;
    let mut lines = text.lines();
    let plan = header(lines.next().unwrap_or_default(), phase, attempt)?;
    let mut rows: Vec<Stage> = Vec::new();
    let mut stop = None;
    while let Some(line) = lines.next() {
        if let Some(code) = line.strip_prefix("stop\t") {
            stop = Some(terminal(&rows, code, lines.next())?);
            break;
        }
        let stage = row(line, &mut lines)?;
        require(
            !rows
                .iter()
                .any(|r| (r.name, r.role) == (stage.name, stage.role)),
            "Etapa repetida",
        )?;
        rows.push(stage);
    }
    Ok(Record { plan, rows, stop })
}

pub fn read(root: &Path, run: &str) -> io::Result<Record> {
    let (text, _) = read_local(root, run, "stages-v1.tsv")?;
    parse(&text, "run", run)
}
