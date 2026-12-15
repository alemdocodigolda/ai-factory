use super::{Config, Limits, Member, destination, scope};
use crate::bootstrap::roles::{ROLES, Role, template};
use std::{collections::BTreeSet, ffi::OsString, process::ExitCode};

struct Request<'a> {
    stages: &'static [&'static str],
    limits: Limits<'a>,
    required: BTreeSet<&'a str>,
    independent: bool,
    team: Option<Config<'a>>,
}

fn parse(args: &[OsString]) -> Option<Request<'_>> {
    let (flow, args) = args.split_first()?;
    let stages: &[&str] = match flow.to_str()? {
        "planned" => &["plan", "qa", "run"],
        "manual" => &["run"],
        _ => return None,
    };
    let (limits, options) = Limits::parse(args)?;
    let mut request = Request {
        stages,
        limits,
        required: BTreeSet::new(),
        independent: false,
        team: None,
    };
    request.select(options)?;
    Some(request)
}

impl<'a> Request<'a> {
    fn select(&mut self, mut args: &'a [OsString]) -> Option<()> {
        while let Some((flag, rest)) = args.split_first() {
            args = rest;
            match flag.to_str()? {
                "--require-security" => {
                    self.required.insert("security");
                }
                "--independent-review" => self.independent = true,
                _ => {
                    let (value, more) = rest.split_first()?;
                    args = more;
                    self.option(flag, value)?;
                }
            }
        }
        Some(())
    }

    fn option(&mut self, flag: &OsString, value: &'a OsString) -> Option<()> {
        if flag == "--require" {
            let role = ROLES
                .iter()
                .find(|r| r.id == value.to_str().unwrap_or_default())?;
            self.required.insert(role.id);
        } else if self.team.is_none() {
            self.team = Some(Config::parse(flag, value)?);
        } else {
            return None;
        }
        Some(())
    }

    fn reason(&self, stage: &str, role: &Role, present: bool) -> Option<&'static str> {
        if stage != "run" {
            return Some("stage-required");
        }
        if self.required.contains(role.id) {
            return Some(if role.id == "security" {
                "protected"
            } else {
                "requested"
            });
        }
        if role.required() {
            return Some("run-required");
        }
        (self.team.is_some() && present).then_some("explicit-team")
    }

    fn route(&self, worker: &Member, members: &[Member]) -> Result<&'static str, &'static str> {
        let route = destination(worker.adapter).ok_or("destino desconhecido")?;
        if let Some(reason) = self.limits.exclusion(worker, route) {
            return Err(reason);
        }
        if self.independent
            && worker.role.id == "reviewer"
            && members
                .iter()
                .any(|m| m.role.id == "engineer" && m.adapter.provider == worker.adapter.provider)
        {
            return Err("revisão exige outro fornecedor");
        }
        Ok(route)
    }

    fn assignment(
        &self,
        stage: &str,
        role: &Role,
        members: &[Member],
    ) -> Result<bool, &'static str> {
        let id = role.id;
        let Some(data) = scope(stage, id) else {
            println!("{stage} {id} omit reason=other-stage");
            return Ok(false);
        };
        let member = members.iter().find(|m| m.role.id == id);
        let Some(reason) = self.reason(stage, role, member.is_some()) else {
            println!("{stage} {id} omit reason=not-requested");
            return Ok(false);
        };
        let worker = member.ok_or("função ausente da equipa")?;
        let route = self.route(worker, members)?;
        println!(
            "{stage} {id} include {} {route} {data} reason={reason}",
            worker.name
        );
        Ok(true)
    }

    fn stage(&self, stage: &str, members: &[Member]) -> Option<usize> {
        let mut active = 0;
        let mut blocked = false;
        for role in ROLES {
            match self.assignment(stage, role, members) {
                Ok(include) => active += usize::from(include),
                Err(reason) => {
                    println!("{stage} {} blocked reason={reason}", role.id);
                    blocked = true;
                }
            }
        }
        if blocked {
            return None;
        }
        let entries = if stage == "run" && self.team.is_none() {
            active
        } else {
            members.len()
        };
        println!("{stage} entries={entries} active={active} max_calls={active}");
        Some(active)
    }

    fn recommend(&self) -> Option<usize> {
        // Only the implicit catalogue is a pool. An operator's team is fixed.
        let catalogue = Config::Preset(template("full")?);
        let Ok(members) = self.team.as_ref().unwrap_or(&catalogue).members() else {
            println!("team blocked reason=equipa indisponível ou inválida");
            return None;
        };
        let mut total = Some(0);
        for stage in self.stages {
            let count = self.stage(stage, &members);
            total = total.zip(count).map(|(n, k)| n + k);
        }
        total
    }
}

pub fn recommend(args: &[OsString]) -> ExitCode {
    if let Some((kind, rest)) = args.split_first()
        && kind == "model"
    {
        return super::super::replay::compare::models::start(rest);
    }
    let Some(request) = parse(args) else {
        eprintln!("Indique planned ou manual, destinos e opções válidas.");
        return ExitCode::from(2);
    };
    match request.recommend() {
        Some(total) => {
            println!("status=recommended max_calls={total}");
            ExitCode::SUCCESS
        }
        None => {
            println!("status=blocked");
            ExitCode::FAILURE
        }
    }
}
