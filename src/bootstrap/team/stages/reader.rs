use super::super::roles::ROLES;
use crate::bootstrap::agent_ids;
use std::io::{self, Error};

pub struct Stage {
    pub name: &'static str,
    pub role: &'static str,
    pub adapter: &'static str,
    pub outcome: &'static str,
    pub elapsed_ms: Option<u64>,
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
