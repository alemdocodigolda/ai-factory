use super::super::{Call, evidence::validate_id, stops};
use super::*;
use crate::bootstrap::AGENTS;
use std::{cell::Cell, os::unix::fs::MetadataExt};

mod reply;
mod verify;

pub(super) fn input(run: &Run<'_>, member: &super::super::Member, guided: bool) -> String {
    let instructions = match member.role.id {
        "reviewer" => reply::REVIEW,
        "qa" if !guided => &plan::qa::instructions(run.profile),
        _ => return worker_input(run, member),
    };
    member.prompt(&run.goal, instructions, &scope::context(&run.selected))
}

// Only the selected member receives a permit. The other members keep their
// simulators, even when they happen to have the same registered adapter.
pub(in crate::bootstrap::team) struct Permit {
    input: String,
    worker: String,
    model: Option<&'static str>,
    pub(in crate::bootstrap::team) guided: bool,
    keep_test: bool,
    spent: Cell<bool>,
}

pub(in crate::bootstrap::team) fn identity(
    adapter: &Adapter,
    path: Option<&Path>,
    model: Option<&str>,
) -> io::Result<String> {
    let mut fields = format!(
        "{}\0{}\0{}\0",
        adapter.id,
        adapter.provider,
        adapter.team_args(model)?.join("\0")
    )
    .into_bytes();
    if let Some(path) = path {
        program(&mut fields, path)?;
    }
    project::sha256(&fields)
}

pub(in crate::bootstrap::team) fn program(fields: &mut Vec<u8>, path: &Path) -> io::Result<()> {
    let stat = path.metadata()?;
    fields.extend(path.as_os_str().as_encoded_bytes());
    for v in [
        stat.dev(),
        stat.ino(),
        stat.len(),
        stat.ctime() as u64,
        stat.ctime_nsec() as u64,
    ] {
        fields.extend(v.to_le_bytes());
    }
    Ok(())
}

pub(in crate::bootstrap::team) fn client_status(answer: &io::Result<String>) -> &'static str {
    match answer {
        Ok(_) => "returned",
        Err(e) if e.kind() == io::ErrorKind::TimedOut => "timeout",
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
            ) =>
        {
            "unavailable"
        }
        Err(_) => "failed",
    }
}

impl Permit {
    fn consume(&self, prompt: &str) -> io::Result<()> {
        require(
            !self.spent.replace(true) && prompt == self.input,
            "Pedido não autorizado",
        )
    }

    pub(in crate::bootstrap::team) fn invoke(
        &self,
        call: Call<'_>,
        prompt: &str,
        report: &mut File,
    ) -> io::Result<String> {
        self.consume(prompt)?;
        let member = call.member;
        let adapter = member.adapter;
        let path = adapter.path();
        require(
            identity(adapter, path.as_deref(), self.model)? == self.worker,
            "O cliente mudou",
        )?;
        let (mut answer, reported) = call.invoke(path, prompt, self.model);
        if member.role.id == "qa" && !self.guided && answer.as_deref().is_ok_and(reply::refused) {
            answer = Ok("REQUEST_CHANGES".into());
        }
        let proposal = (member.role.id != "reviewer").then_some(member.role.id);
        Self::response(proposal, report, answer, self.model, reported)
    }

    pub(in crate::bootstrap::team) fn response(
        proposal: Option<&str>,
        report: &mut File,
        answer: io::Result<String>,
        requested: Option<&str>,
        reported: Option<&str>,
    ) -> io::Result<String> {
        writeln!(report, "client_status={}", client_status(&answer))?;
        if let Some(requested) = requested {
            record_model(report, requested, reported, answer.is_ok())?;
        }
        let answer = answer.map_err(stops::provider)?;
        if let Some(role) = proposal
            && answer == "REQUEST_CHANGES"
        {
            writeln!(report, "result=refused")?;
            return Err(stops::refusal(&answer, role));
        }
        Ok(answer)
    }

    pub(super) fn specialist(
        &self,
        call: Call<'_>,
        input: &str,
        dir: &Path,
        report: &mut File,
    ) -> io::Result<()> {
        let member = call.member;
        writeln!(report, "dispatch={}", member.role.id)?;
        let answer = self.invoke(call, input, report)?;
        match member.role.id {
            "reviewer" => record_review(member, &answer, dir, report),
            "qa" => self.record_test(&answer, dir, report),
            _ => invalid_reply(report),
        }
    }

    fn record_test(&self, answer: &str, dir: &Path, report: &mut File) -> io::Result<()> {
        let Ok(test) = reply::test_source(answer, self.guided) else {
            return invalid_reply(report);
        };
        if self.keep_test {
            private(&dir.join(verify::TEST))?.write_all(test.as_bytes())?;
        }
        writeln!(
            report,
            "qa_sha256={}\nresult=review_required",
            project::sha256(test.as_bytes())?
        )
    }
}

fn record_review(
    member: &super::super::Member,
    answer: &str,
    dir: &Path,
    report: &mut File,
) -> io::Result<()> {
    let Some((decision, reason)) = reply::review(answer) else {
        return invalid_reply(report);
    };
    if let Some(reason) = reason {
        writeln!(report, "review_reason={reason}")?;
    }
    dispatch::record(member, decision, dir, report).map(|_| ())
}

fn record_model(
    report: &mut File,
    requested: &str,
    reported: Option<&str>,
    returned: bool,
) -> io::Result<()> {
    let matched = Some(requested) == reported;
    let status = if returned && matched {
        "verified"
    } else {
        "unverified"
    };
    writeln!(
        report,
        "reported_model={}\nmodel_verification={status}",
        reported.unwrap_or("-")
    )?;
    if !matched && returned {
        return invalid_reply(report);
    }
    Ok(())
}

fn invalid_reply(report: &mut File) -> io::Result<()> {
    writeln!(report, "result=invalid_reply")?;
    Err(stops::INVALID.error())
}

struct Trial<'a> {
    case: Input<'static>,
    keep_test: bool,
    adapter: &'static Adapter,
    model: Option<&'static str>,
    skill: Option<skill::Skill<'a>>,
    guidance: Option<(&'a str, &'a str)>,
    approval: Option<(&'a str, &'a str)>,
}

fn parse<'a>(args: &[&'a str]) -> Option<Trial<'a>> {
    let [
        "--case",
        id,
        "--version",
        "1",
        "--role",
        role,
        "--adapter",
        adapter,
        "--max-calls",
        "1",
        rest @ ..,
    ] = args
    else {
        return None;
    };
    let adapter = AGENTS.iter().find(|a| a.id == *adapter)?;
    let case = CASES
        .iter()
        .find(|c| c.id == *id && c.version == 1 && c.role == *role && c.role != "control")?;
    let (model, rest) = match rest {
        ["--model", id, remaining @ ..] => (Some(adapter.trial_model(id)?), remaining),
        _ => (None, rest),
    };
    selection(*case, adapter, model, rest)
}

fn selection<'a>(
    case: Input<'static>,
    adapter: &'static Adapter,
    model: Option<&'static str>,
    rest: &[&'a str],
) -> Option<Trial<'a>> {
    let (guidance, skill, rest) = match rest {
        [
            "--guidance",
            path,
            side @ ("current" | "proposed"),
            tail @ ..,
        ] if case.role == "qa" && model.is_some() => (Some((*path, *side)), None, tail),
        ["--skill", id, tail @ ..] if model.is_some() => {
            (None, Some(skill::Skill::current(case.role, id).ok()?), tail)
        }
        _ => (None, None, rest),
    };
    let (keep_test, approval) = consent(rest, case.role == "qa" && guidance.is_none())?;
    Some(Trial {
        skill,
        keep_test,
        guidance,
        model,
        case,
        adapter,
        approval,
    })
}

fn consent<'a>(rest: &[&'a str], can_keep: bool) -> Option<(bool, Option<(&'a str, &'a str)>)> {
    let (keep, rest) = match rest {
        ["--keep-test", tail @ ..] if can_keep => (true, tail),
        _ => (false, rest),
    };
    match rest {
        [] => Some((keep, None)),
        ["--attempt", id, "--approve", hash] => Some((keep, Some((id, hash)))),
        _ => None,
    }
}

pub(super) fn now() -> io::Result<u64> {
    Ok(std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(Error::other)?
        .as_secs())
}

fn confirm(dir: &Path, data: &[u8], hash: &str, approval: &str) -> io::Result<File> {
    require(hash == approval, "Aprovação inválida")?;
    let preview = project::regular(&dir.join("preview.txt"))?;
    require(preview.as_bytes() == data, "Pré-visualização alterada")?;
    // Exclusive create consumes the approval even on error or interruption.
    let mut report = private(&dir.join("attempt.txt"))?;
    report.write_all(data)?;
    writeln!(report, "approval_sha256={hash}\nstarted_unix={}", now()?)?;
    Ok(report)
}

impl Trial<'_> {
    fn directory(&self, fresh: &str) -> io::Result<PathBuf> {
        let Some((id, _)) = self.approval else {
            return output(fresh);
        };
        validate_id(id)?;
        let dir = output_root()?.join(id);
        let stat = dir.symlink_metadata()?;
        require(
            stat.is_dir() && stat.mode() & 0o077 == 0,
            "Diretório de avaliação inválido",
        )?;
        Ok(dir)
    }

    fn bind(&self, run: &mut Run<'_>) -> io::Result<()> {
        if let Some(item) = &self.skill {
            item.apply(run, self.case.role)?;
        }
        let pos = run
            .members
            .iter()
            .position(|m| m.role.id == self.case.role)
            .ok_or(Error::other("Papel inexistente"))?;
        let input = input(run, &run.members[pos], self.guidance.is_some());
        let worker = identity(self.adapter, self.adapter.path().as_deref(), self.model)?;
        let member = &mut run.members[pos];
        member.adapter = self.adapter;
        member.permit = Some(Permit {
            input,
            worker,
            model: self.model,
            guided: self.guidance.is_some(),
            keep_test: self.keep_test,
            spent: Cell::new(false),
        });
        Ok(())
    }

    fn preview(
        &self,
        run: &Run<'_>,
        dir: &Path,
        config: &str,
        digest: &str,
    ) -> io::Result<Vec<u8>> {
        let id = dir.file_name().unwrap().to_str().unwrap();
        let stat = dir.metadata()?;
        let location =
            project::sha256(&[stat.dev().to_le_bytes(), stat.ino().to_le_bytes()].concat())?;
        let permit = run.members.iter().find_map(|m| m.permit.as_ref()).unwrap();
        let mut data = format!(
            "format=1\nmode=trial\norigin=adapter\nattempt={id}\ncase={}\nversion={}\nrole={}\ncase_sha256={digest}\nconfiguration_sha256={config}\n\
            scope={}\ninput_sha256={}\nadapter={}\nprovider={}\nworker_sha256={}\nmax_calls=1\nlocation_sha256={location}\n",
            self.case.id,self.case.version,self.case.role,self.case.scope,
            project::sha256(permit.input.as_bytes())?,self.adapter.id,self.adapter.provider,permit.worker
        ).into_bytes();
        self.disclose(&mut data)?;
        run.describe(&mut data)?;
        Ok(data)
    }

    fn disclose(&self, data: &mut Vec<u8>) -> io::Result<()> {
        if let Some(model) = self.model {
            writeln!(data, "requested_model={model}")?;
        }
        if let Some(item) = &self.skill {
            writeln!(data, "skill={}", item.key())?;
        }
        if self.keep_test {
            writeln!(data, "retained_test={}", verify::TEST)?;
        }
        Ok(())
    }

    fn run(&self) -> io::Result<()> {
        let config = configuration()?;
        let digest = verify(self.case, &config)?;
        let (task, test) =
            fixtures::simulator(self.case.id).ok_or(Error::other("Simulador em falta"))?;
        let temp = Temp::new()?;
        let root = temp.path.join("input");
        let mut run = build(self.case, &root, test)?;
        let dir = self.prepare(&mut run, temp.path.file_name().unwrap().to_str().unwrap())?;
        let data = self.preview(&run, &dir, &config, &digest)?;
        self.submit(&run, &dir, &task, &data)
    }

    fn prepare(&self, run: &mut Run<'_>, fresh: &str) -> io::Result<PathBuf> {
        let plan = if let Some((path, side)) = self.guidance {
            let revision = guidance::Revision::read(Path::new(path))?;
            revision.version(side)?.apply(run, self.case)?;
            Some(revision)
        } else {
            None
        };
        self.bind(run)?;
        let dir = self.directory(fresh)?;
        if let Some(plan) = plan {
            plan.snapshot(&dir, self.approval.is_some())?;
        }
        Ok(dir)
    }

    fn submit(&self, run: &Run<'_>, dir: &Path, task: &Task, data: &[u8]) -> io::Result<()> {
        if let Some(item) = &self.skill {
            item.snapshot(dir, self.approval.is_some())?;
        }
        let hash = project::sha256(data)?;
        if let Some((_, approval)) = self.approval {
            let mut report = confirm(dir, data, &hash, approval)?;
            println!("{}", dir.display());
            return observe(run, dir, task, &mut report);
        }
        private(&dir.join("preview.txt"))?.write_all(data)?;
        print!("{}", String::from_utf8_lossy(data));
        println!("approval_sha256={hash}");
        println!(
            "Uma invocação do cliente. Envia apenas instruções da função, objetivo e ficheiro indicado. Sem limite monetário."
        );
        Ok(())
    }
}

pub(in crate::bootstrap) fn start(args: &[OsString]) -> ExitCode {
    let words = args
        .iter()
        .map(|word| word.to_str())
        .collect::<Option<Vec<_>>>();
    if let Some(["verify", rest @ ..]) = words.as_deref() {
        return verify::start(rest);
    }
    let Some(trial) = words.as_deref().and_then(parse) else {
        return ExitCode::from(2);
    };
    match trial.run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => {
            eprintln!(
                "Ensaio interrompido. Verifique a autorização, os pré-requisitos e os registos locais."
            );
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bootstrap::process::capture;
    use std::{process::Command, time::Duration};

    #[test]
    fn guidance_requires_qa_and_an_explicit_supported_model() {
        let mut args = [
            "--case",
            "qa-order",
            "--version",
            "1",
            "--role",
            "qa",
            "--adapter",
            "claude",
            "--max-calls",
            "1",
            "--model",
            "claude-sonnet-4-6",
            "--guidance",
            "plan",
            "proposed",
        ];
        assert_eq!(parse(&args).unwrap().guidance, Some(("plan", "proposed")));
        assert!(!parse(&args).unwrap().keep_test);
        let mut incompatible = args.to_vec();
        incompatible.push("--keep-test");
        assert!(parse(&incompatible).is_none());
        let mut unbound = args.to_vec();
        unbound.drain(10..12);
        assert!(parse(&unbound).is_none());
        args[1] = "review-a";
        args[5] = "reviewer";
        assert!(parse(&args).is_none());
    }

    #[test]
    fn stopped_client_is_a_timeout_not_an_invalid_reply() {
        let result = capture(
            Command::new("/bin/sleep").arg("3"),
            b"",
            Duration::from_millis(25),
        )
        .map(|(_, answer)| answer);
        let tmp = Temp::new().unwrap();
        let file = tmp.path.join("attempt.txt");
        let mut report = private(&file).unwrap();
        assert_eq!(
            Permit::response(Some("engineer"), &mut report, result, None, None)
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );
        assert_eq!(fs::read_to_string(file).unwrap(), "client_status=timeout\n");
    }

    #[test]
    fn trial_does_not_confirm_a_failed_client_even_if_the_id_matches() {
        let tmp = Temp::new().unwrap();
        let model = Some("claude-opus-4-6");
        for (i, reported) in [model, None].into_iter().enumerate() {
            let file = tmp.path.join(i.to_string());
            let mut report = private(&file).unwrap();
            let failed = Err(Error::from(io::ErrorKind::TimedOut));
            assert_eq!(
                Permit::response(Some("engineer"), &mut report, failed, model, reported)
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::TimedOut
            );
            assert_eq!(
                fs::read_to_string(file).unwrap(),
                format!(
                    "client_status=timeout\nreported_model={}\nmodel_verification=unverified\n",
                    reported.unwrap_or("-")
                )
            );
        }
    }

    #[test]
    fn the_one_shot_permit_rejects_changed_input_and_a_second_use() {
        let permit = Permit {
            input: "approved".into(),
            worker: "fixed".into(),
            model: None,
            guided: false,
            keep_test: false,
            spent: Cell::new(false),
        };
        assert!(permit.consume("changed").is_err());
        assert!(permit.consume("approved").is_err());
        let next = Permit {
            spent: Cell::new(false),
            ..permit
        };
        assert!(next.consume("approved").is_ok());
        assert!(next.consume("approved").is_err());
    }
}
