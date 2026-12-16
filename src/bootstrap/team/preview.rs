mod inputs;
mod skills;
use super::{Member, Profile, Run, eligibility, evidence::require, github, plan, project, replay};
pub(super) use inputs::Job;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    io::{self, Error},
    path::{Path, PathBuf},
    process::ExitCode,
};

pub(super) struct Assignment {
    pub(super) role: &'static str,
    pub(super) model: Option<&'static str>,
    pub(super) identity: String,
}

pub(super) struct Selection<'a> {
    pub(super) root: &'a Path,
    pub(super) stage: &'a str,
    pub(super) job: Job<'a>,
    pub(super) workers: Vec<Assignment>,
    pub(super) max_calls: usize,
    pub(super) context_sha256: String,
    pub(super) selection_sha256: String,
    pub(super) guidance: Option<replay::guidance::Lease>,
}

enum Choice<'a> {
    Manual(&'a str),
    Recommendation(&'a str, &'a [OsString]),
}

struct Options<'a> {
    limits: eligibility::Limits<'a>,
    defaults: bool,
    protected: bool,
    issue: Option<&'a Path>,
    models: BTreeMap<&'a str, Choice<'a>>,
    skills: Vec<super::preferences::Decision>,
    preferences: Vec<&'a str>,
    evidence: Vec<String>,
    guidance: Option<&'a [OsString]>,
    alignment: Option<&'a str>,
    attempt: Option<&'a str>,
    en: bool,
    baseline: &'a str,
    cap: usize,
}

fn attempt(value: &OsString) -> io::Result<&str> {
    let id = value.to_str().ok_or(Error::other("attempt"))?;
    require(
        (1..=64).contains(&id.len()) && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'),
        "attempt",
    )?;
    Ok(id)
}

fn english(language: &OsString) -> io::Result<bool> {
    match language.to_str() {
        Some("en") => Ok(true),
        Some("pt") => Ok(false),
        _ => Err(Error::other("language")),
    }
}

fn options(args: &[OsString]) -> io::Result<(&str, Options<'_>, &[OsString])> {
    let [stage, lang, language, base, preset, max, calls, rest @ ..] = args else {
        return Err(Error::other("options"));
    };
    require(
        [lang, base, max].map(|s| s.to_str().unwrap_or_default())
            == ["--lang", "--baseline", "--max-calls"],
        "options",
    )?;
    let (limits, rest) = eligibility::Limits::parse(rest).ok_or(Error::other("routes"))?;
    let mut opt = Options {
        limits,
        defaults: false,
        protected: false,
        issue: None,
        models: BTreeMap::new(),
        skills: Vec::new(),
        preferences: Vec::new(),
        evidence: Vec::new(),
        guidance: None,
        alignment: None,
        attempt: None,
        en: english(language)?,
        baseline: preset.to_str().ok_or(Error::other("baseline"))?,
        cap: calls
            .to_str()
            .and_then(|s| s.parse().ok())
            .ok_or(Error::other("limit"))?,
    };
    let stage = stage.to_str().ok_or(Error::other("stage"))?;
    let command = opt.parse(rest)?;
    Ok((stage, opt, command))
}

impl<'a> Options<'a> {
    fn flag(&mut self, flag: &OsString) -> io::Result<()> {
        let opt = if flag == "--defaults" {
            &mut self.defaults
        } else {
            &mut self.protected
        };
        require(!*opt, "duplicate_flag")?;
        *opt = true;
        Ok(())
    }

    fn parse(&mut self, mut args: &'a [OsString]) -> io::Result<&'a [OsString]> {
        while let Some((flag, rest)) = args.split_first() {
            args = match flag.to_str() {
                Some("--") => return Ok(rest),
                Some("--defaults" | "--require-security") => {
                    self.flag(flag)?;
                    rest
                }
                Some("--recommend" | "--guidance") => self.proof(flag, rest)?,
                _ => self.pair(flag, rest)?,
            };
        }
        Err(Error::other("options"))
    }

    fn pair(&mut self, flag: &OsString, args: &'a [OsString]) -> io::Result<&'a [OsString]> {
        let (value, tail) = args.split_first().ok_or(Error::other("option"))?;
        if flag == "--alignment" {
            let id = value.to_str().ok_or(Error::other("alignment"))?;
            require(self.alignment.replace(id).is_none(), "alignment")?;
        } else if let Some(action @ ("--skill" | "--without-skill" | "--preferences")) =
            flag.to_str()
        {
            self.skill(action, value)?;
        } else {
            self.option(flag, value)?;
        }
        Ok(tail)
    }

    fn proof(&mut self, flag: &OsString, args: &'a [OsString]) -> io::Result<&'a [OsString]> {
        if flag == "--recommend" {
            return self.recommend(args);
        }
        let (request, tail) = args.split_at_checked(5).ok_or(Error::other("guidance"))?;
        require(
            self.guidance.replace(request).is_none(),
            "duplicate_guidance",
        )?;
        Ok(tail)
    }

    fn recommend(&mut self, args: &'a [OsString]) -> io::Result<&'a [OsString]> {
        let [role, task, rest @ ..] = args else {
            return Err(Error::other("evidence"));
        };
        let role = role.to_str().ok_or(Error::other("role"))?;
        let task = task.to_str().ok_or(Error::other("workload"))?;
        let (opts, tail) = rest.split_at_checked(6).ok_or(Error::other("evidence"))?;
        require(
            self.models
                .insert(role, Choice::Recommendation(task, opts))
                .is_none(),
            "duplicate_model",
        )?;
        Ok(tail)
    }

    fn option(&mut self, flag: &OsString, value: &'a OsString) -> io::Result<()> {
        match flag.to_str() {
            Some("--max-cost") => Err(Error::other("financial_cap")),
            Some("--issue-file") if self.issue.is_none() => {
                self.issue = Some(Path::new(value));
                Ok(())
            }
            Some("--attempt") if self.attempt.is_none() => {
                self.attempt = Some(attempt(value)?);
                Ok(())
            }
            Some("--model") => {
                let (role, id) = value
                    .to_str()
                    .and_then(|s| s.split_once('='))
                    .ok_or(Error::other("model"))?;
                require(
                    self.models.insert(role, Choice::Manual(id)).is_none(),
                    "duplicate_model",
                )
            }
            _ => Err(Error::other("option")),
        }
    }

    fn recommended(
        &mut self,
        stage: &str,
        profile: Profile,
        m: &Member,
        task: &str,
        opts: &[OsString],
    ) -> io::Result<(Option<&'static str>, &'static str)> {
        let name = match profile {
            Profile::Rust => "rust",
            Profile::Node => "node",
        };
        let s = replay::compare::models::select(stage, name, task, m, &self.limits, opts)
            .map_err(Error::other)?;
        println!(
            "historical · {}\nreason={}\nevidence_sha256={}",
            s.report, s.reason, s.evidence_sha256
        );
        self.evidence.push(s.evidence_sha256);
        Ok((Some(s.model.ok_or(Error::other("unresolved"))?), s.reason))
    }

    fn model(
        &mut self,
        stage: &str,
        profile: Profile,
        m: &Member,
    ) -> io::Result<(Option<&'static str>, &'static str)> {
        match self.models.remove(m.role.id) {
            Some(Choice::Recommendation(task, opts)) => {
                self.recommended(stage, profile, m, task, opts)
            }
            Some(Choice::Manual(id)) => Ok((
                Some(
                    m.adapter
                        .trial_model(id)
                        .ok_or(Error::other("unverified_model"))?,
                ),
                "manual",
            )),
            None if self.defaults => Ok((None, "explicit-default")),
            _ => Err(Error::other("unresolved")),
        }
    }

    fn assignments(
        &mut self,
        root: &Path,
        stage: &str,
        job: &mut Job<'_>,
    ) -> io::Result<Vec<Assignment>> {
        let rows: Vec<_> = job
            .members()
            .iter()
            .map(|m| self.assign(stage, job.profile(), m))
            .collect();
        require(self.models.is_empty(), "inactive_role")?;
        let assignments = rows.into_iter().collect::<io::Result<_>>()?;
        self.attach_skills(root, job)?;
        Ok(assignments)
    }

    fn assign(&mut self, stage: &str, profile: Profile, m: &Member) -> io::Result<Assignment> {
        let role = m.role.id;
        let scope = eligibility::scope(stage, role).ok_or(Error::other("scope"))?;
        let route = eligibility::destination(m.adapter).ok_or(Error::other("route"))?;
        require(self.limits.exclusion(m, route).is_none(), "ineligible")?;
        let (model, reason) = self.model(stage, profile, m).inspect_err(|_| {
            println!(
                "role={role} worker={} destination={route} scope={scope} model=unresolved",
                m.name
            )
        })?;
        let path = m.adapter.path().ok_or(Error::other("client"))?;
        let identity = replay::trial::identity(m.adapter, Some(&path), model)?;
        let name = model.unwrap_or("client-default");
        println!(
            "role={role} worker={} adapter={} destination={route} scope={scope} model={name} reason={reason}",
            m.name, m.adapter.id
        );
        Ok(Assignment {
            role,
            model,
            identity,
        })
    }

    fn align(&self, root: &Path, job: &mut Job<'_>) -> io::Result<()> {
        if let Some(id) = self.alignment {
            require(self.guidance.is_none(), "alignment")?;
            super::discover::align::apply(root, id, job).map_err(|_| Error::other("alignment"))?;
        }
        Ok(())
    }

    fn describe(&self, stage: &str, job: &Job<'_>) -> io::Result<()> {
        require(!self.protected || stage == "run", "security_stage")?;
        let baseline = super::roles::template(self.baseline).ok_or(Error::other("baseline"))?;
        let count = super::scope::team(&baseline)?
            .into_iter()
            .filter(|m| eligibility::scope(stage, m.role.id).is_some())
            .count();
        let size = job.members().len();
        require(count > 0, "baseline")?;
        let (label, notice) = if self.en {
            (
                "Call ceiling",
                "Unknown usage and cost. No observed savings.",
            )
        } else {
            (
                "Limite de chamadas",
                "Utilização e custo desconhecidos. Sem poupança observada.",
            )
        };
        println!(
            "{label} · stage={stage} profile={:?} baseline={count} proposed={size} max_calls={}",
            job.profile(),
            self.cap
        );
        if matches!(job, Job::Run(_, Some(_), _)) {
            println!("workflow_baseline=2+1+{count} workflow_proposed=2+1+{size}");
        }
        println!("usage=unknown cost=unknown · {notice}");
        if self.en {
            println!(
                "Per role · worker, destination, input scope, model and reason. Client default means the model is not pinned."
            );
        } else {
            println!(
                "Por função · trabalhador, destino, âmbito, modelo e motivo. Com o padrão do cliente, o modelo fica por confirmar."
            );
        }
        require(size <= self.cap, "call_limit")
    }
}

fn bind(bytes: &mut Vec<u8>, field: &[u8]) {
    bytes.push(0);
    bytes.extend(field);
}

impl Selection<'_> {
    fn context(&self) -> io::Result<String> {
        let root = self.root.canonicalize()?;
        let revision = if root.join(".git").try_exists()? {
            github::git(&root, &["rev-parse", "HEAD"])?
        } else {
            String::new()
        };
        let mut data = root.as_os_str().as_encoded_bytes().to_vec();
        data.extend(
            format!(
                "\0{revision}\0{}\0{:?}\0{}",
                self.stage,
                self.job.profile(),
                self.job.fingerprint()?
            )
            .as_bytes(),
        );
        project::sha256(&data)
    }

    fn seal(&self, args: &[OsString], evidence: &[String]) -> io::Result<String> {
        let mut bytes = format!("selection-v1\0{}", self.context_sha256).into_bytes();
        // A rebuild that changes the stage prompt must invalidate a pending review.
        bytes.extend(include_bytes!("dispatch.rs"));
        for arg in args {
            bind(&mut bytes, arg.as_encoded_bytes());
        }
        match &self.job {
            Job::Plan(..) => bind(&mut bytes, include_bytes!("plan.rs")),
            Job::Qa(_, path, _) => {
                bind(&mut bytes, include_bytes!("plan/qa.rs"));
                bind(&mut bytes, path.as_os_str().as_encoded_bytes());
            }
            Job::Run(_, Some(id), _) => bind(&mut bytes, id.as_bytes()),
            Job::Run(_, None, _) => {}
        }
        for digest in evidence {
            bind(&mut bytes, digest.as_bytes());
        }
        self.bind_workers(&mut bytes)?;
        project::sha256(&bytes)
    }

    fn bind_workers(&self, bytes: &mut Vec<u8>) -> io::Result<()> {
        for (worker, m) in self.workers.iter().zip(self.job.members()) {
            let identity = format!(
                "\0{}\0{}\0{}\0{}\0{}\0{}\0{}",
                worker.role,
                worker.model.unwrap_or_default(),
                worker.identity,
                m.name,
                m.role.title,
                m.role.practice,
                m.guidance
            );
            bytes.extend(identity.as_bytes());
            if !m.skills.is_empty() {
                bind(bytes, m.skills.as_bytes());
            }
            for value in [
                eligibility::destination(m.adapter),
                eligibility::scope(self.stage, worker.role),
            ] {
                bind(bytes, value.ok_or(Error::other("route"))?.as_bytes());
            }
        }
        Ok(())
    }
}

pub(super) fn prepare(args: &[OsString]) -> io::Result<Selection<'_>> {
    let (stage, mut opt, command) = options(args)?;
    let (root, mut job) = Job::read(stage, command, opt.issue, opt.protected)?;
    opt.align(root, &mut job)?;
    opt.describe(stage, &job)?;
    let workers = opt.assignments(root, stage, &mut job)?;
    let guidance = opt
        .guidance
        .map(|request| replay::guidance::select(root, &mut job, &workers, request))
        .transpose()?;
    let mut selection = Selection {
        guidance,
        root,
        stage,
        job,
        workers,
        max_calls: opt.cap,
        context_sha256: String::new(),
        selection_sha256: String::new(),
    };
    selection.context_sha256 = selection.context()?;
    selection.selection_sha256 = selection.seal(args, &opt.evidence)?;
    Ok(selection)
}

pub fn preview(args: &[OsString]) -> ExitCode {
    match prepare(args) {
        Ok(s) => {
            println!("context_sha256={}", s.context_sha256);
            println!(
                "status=preview stage={} limit={}\nselection_sha256={}",
                s.stage, s.max_calls, s.selection_sha256
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            println!("status=incomplete reason={}", reason(&error));
            ExitCode::FAILURE
        }
    }
}

fn reason(error: &io::Error) -> String {
    let code = error.to_string();
    match code.as_str() {
        "call_limit" | "financial_cap" | "unresolved" | "ineligible" | "alignment"
        | "invalid_skill" | "skill_limit" | "unverified_model" => code,
        _ => "invalid_selection".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guidance_requires_five_explicit_fields_once() {
        let options_for = |tail: &[&str]| {
            let args = [
                "qa",
                "--lang",
                "en",
                "--baseline",
                "full",
                "--max-calls",
                "1",
                "--allow",
                "claude@Anthropic",
                "--limit",
                "claude@Anthropic",
            ]
            .iter()
            .chain(tail)
            .chain(["--"].iter())
            .map(OsString::from)
            .collect::<Vec<_>>();
            options(&args).is_ok()
        };
        let request = [
            "--guidance",
            "qa-deadline",
            "id",
            "plan",
            "current",
            "proposed",
        ];
        assert!(options_for(&request));
        assert!(!options_for(&request[..5]));
        assert!(!options_for(&[request, request].concat()));
    }

    #[test]
    fn review_fields_keep_boundaries_and_empty_arguments() {
        let mut bytes = Vec::new();
        for field in ["ab", "", "c"] {
            bind(&mut bytes, field.as_bytes());
        }
        assert_eq!(bytes, b"\0ab\0\0c");
        assert!(attempt(&OsString::new()).is_err());
        assert!(attempt(&"a".repeat(64).into()).is_ok());
    }
}
