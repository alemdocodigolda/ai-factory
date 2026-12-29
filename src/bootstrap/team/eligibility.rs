mod recommend;
pub use recommend::recommend;

use super::{super::AGENTS, Adapter, Config, Member};
use std::{collections::BTreeMap, ffi::OsString, process::ExitCode};

// Additional prompt data in plan::prepare, chain::divide, Plan::request_test and Run::{implement, review}.
pub(super) fn scope(stage: &str, role: &str) -> Option<&'static str> {
    match (stage, role) {
        ("plan" | "run", "product") => Some("goal"),
        ("plan", "architect") => Some("paths"),
        ("divide", "architect") => Some("map"),
        ("qa" | "divide", "qa") | ("run", "architect" | "engineer") => Some("source"),
        ("run", "qa" | "security" | "reviewer" | "release") => Some("diff"),
        _ => None,
    }
}

// Both reviewed text adapters are remote. New bindings require an explicit review.
pub(super) fn destination(adapter: &Adapter) -> Option<&'static str> {
    match (adapter.id, adapter.provider) {
        ("codex", "OpenAI") => Some("codex@OpenAI"),
        ("claude", "Anthropic") => Some("claude@Anthropic"),
        _ => None,
    }
}

pub(super) fn routes(value: &str) -> Option<Vec<&str>> {
    if matches!(value, "local" | "none") {
        return Some(vec![value]);
    }
    value
        .split(',')
        .map(|item| AGENTS.iter().filter_map(destination).find(|&d| d == item))
        .collect()
}

pub(super) struct Limits<'a> {
    allow: Vec<&'a str>,
    limit: Vec<&'a str>,
}

struct Query<'a> {
    role: &'a str,
    limits: Limits<'a>,
    worker: Option<&'a str>,
    model: bool,
    teams: Vec<Config<'a>>,
}

fn parse<'a>(role: &'a str, args: &'a [OsString]) -> Option<Query<'a>> {
    let (limits, options) = Limits::parse(args)?;
    let mut query = Query {
        role,
        limits,
        worker: None,
        model: false,
        teams: Vec::new(),
    };
    query.select(options)?;
    Some(query)
}

impl<'a> Query<'a> {
    fn select(&mut self, options: &'a [OsString]) -> Option<()> {
        for option in options.chunks(2) {
            let [key, value] = option else { return None };
            match key.to_str()? {
                "--worker" if self.worker.is_none() => self.worker = Some(value.to_str()?),
                "--model" if !self.model => self.model = true,
                _ => self.teams.push(Config::parse(key, value)?),
            }
        }
        (!self.teams.is_empty()).then_some(())
    }

    fn candidates(&self) -> Result<BTreeMap<String, Member>, &'static str> {
        let mut candidates = BTreeMap::<String, Member>::new();
        for team in &self.teams {
            for member in team
                .members()
                .map_err(|_| "Equipa indisponível ou inválida.")?
            {
                if member.role.id != self.role {
                    continue;
                }
                if let Some(old) = candidates.get(&member.name)
                    && (old.adapter.id != member.adapter.id || old.guidance != member.guidance)
                {
                    return Err("Identidade ambígua entre equipas.");
                }
                candidates.insert(member.name.clone(), member);
            }
        }
        if candidates.is_empty() {
            return Err("Função ausente das equipas.");
        }
        Ok(candidates)
    }

    fn exclusion(&self, member: &Member, route: &str) -> Option<&'static str> {
        if self.worker.is_some_and(|id| id != member.name) {
            return Some("identidade diferente da exigida");
        }
        if self.model {
            return Some("modelo não verificável");
        }
        self.limits.exclusion(member, route)
    }
}

impl<'a> Limits<'a> {
    pub(super) fn parse(args: &'a [OsString]) -> Option<(Self, &'a [OsString])> {
        let [allow, allowed, limit, project, options @ ..] = args else {
            return None;
        };
        if allow != "--allow" || limit != "--limit" {
            return None;
        }
        Some((
            Self {
                allow: routes(allowed.to_str()?)?,
                limit: routes(project.to_str()?)?,
            },
            options,
        ))
    }

    pub(super) fn exclusion(&self, member: &Member, route: &str) -> Option<&'static str> {
        if self.allow.contains(&"local") || self.limit.contains(&"local") {
            return Some("exigido processamento local");
        }
        if !self.allow.contains(&route) {
            return Some("excluído pelo operador");
        }
        if !self.limit.contains(&route) {
            return Some("excluído pelo projeto");
        }
        member
            .adapter
            .path()
            .is_none()
            .then_some("executável ausente")
    }
}

pub fn eligible(args: &[OsString]) -> ExitCode {
    let [stage, role, data, options @ ..] = args else {
        eprintln!("Indique a etapa, função e âmbito de dados.");
        return ExitCode::from(2);
    };
    let role = role.to_str().unwrap_or_default();
    if !scope(stage.to_str().unwrap_or_default(), role).is_some_and(|expected| expected == data) {
        eprintln!("Etapa, função ou âmbito de dados incompatível.");
        return ExitCode::from(2);
    }
    let Some(query) = parse(role, options) else {
        eprintln!("Indique destinos válidos em --allow e --limit e selecione as equipas.");
        return ExitCode::from(2);
    };
    let candidates = match query.candidates() {
        Ok(candidates) => candidates,
        Err(reason) => {
            eprintln!("{reason}");
            return ExitCode::FAILURE;
        }
    };
    let mut result = ExitCode::FAILURE;
    for (name, member) in candidates {
        let Some(route) = destination(member.adapter) else {
            println!("{name} destino desconhecido");
            continue;
        };
        let reason = query.exclusion(&member, route).unwrap_or_else(|| {
            result = ExitCode::SUCCESS;
            "elegível"
        });
        println!("{name} {route} {reason}");
    }
    result
}
