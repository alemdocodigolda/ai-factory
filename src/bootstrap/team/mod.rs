pub(super) mod board;
mod checks;
pub(super) mod delivery;
pub(super) mod discover;
mod dispatch;
pub(super) mod eligibility;
mod evidence;
pub mod feedback;
mod github;
pub(super) mod plan;
pub(super) mod preview;
mod pstack;
mod quality;
pub(super) mod replay;
mod scope;
pub(super) mod selection;
mod stages;
pub use stages::skills as skill_evidence;
pub(super) mod stops;
mod swarm;
use stages::{Call, Trace};

use super::{Adapter, Files, Propose, ResultSet, project, review, roles};
use checks::Profile;
use scope::Member;
use std::{
    ffi::OsString,
    fs,
    io::{self, Error, Write},
    path::Path,
    process::ExitCode,
    time::Instant,
};

enum Config<'a> {
    File(&'a Path),
    Preset(String),
}

impl<'a> Config<'a> {
    fn parse(flag: &OsString, value: &'a OsString) -> Option<Self> {
        match flag.to_str()? {
            "--team" => Some(Self::File(Path::new(value))),
            "--preset" => roles::template(value.to_str()?).map(Self::Preset),
            _ => None,
        }
    }

    fn members(&self) -> io::Result<Vec<Member>> {
        match self {
            Self::File(path) => scope::team(&project::regular(path)?),
            Self::Preset(config) => scope::team(config),
        }
    }
}

struct Request<'a> {
    root: &'a Path,
    config: Config<'a>,
    test: &'a Path,
    profile: Profile,
    files: Vec<&'a str>,
    goal: Goal<'a>,
}

enum Goal<'a> {
    Text(&'a str),
    Issue(i32),
}

impl Goal<'_> {
    fn resolve(&self, root: &Path) -> io::Result<(String, Option<String>)> {
        match self {
            Self::Text(text) => Ok((text.to_string(), None)),
            Self::Issue(number) => {
                let issue = github::read(root, *number)?;
                let evidence = issue.evidence()?;
                Ok((issue.goal, Some(evidence)))
            }
        }
    }
}

fn goal<'a>(others: &'a [OsString], last: &'a OsString) -> Option<(&'a [OsString], Goal<'a>)> {
    let value = last.to_str()?;
    if let [files @ .., flag] = others
        && flag == "--issue"
    {
        return Some((files, Goal::Issue(github::number(value)?)));
    }
    let text = value.trim();
    (text != "--issue" && (1..=2000).contains(&text.len())).then_some((others, Goal::Text(text)))
}

fn parse(args: &[OsString]) -> Option<Request<'_>> {
    let [
        project,
        root,
        team,
        config,
        accept,
        test,
        file,
        first,
        others @ ..,
        last,
    ] = args
    else {
        return None;
    };
    if project != "--project" || accept != "--accept" || file != "--file" {
        return None;
    }
    let test = Path::new(test);
    let (others, goal) = goal(others, last)?;
    Some(Request {
        root: Path::new(root),
        config: Config::parse(team, config)?,
        test,
        profile: Profile::from_test(test)?,
        files: paths(first, others)?,
        goal,
    })
}

fn paths<'a>(first: &'a OsString, rest: &'a [OsString]) -> Option<Vec<&'a str>> {
    let mut names = vec![first.to_str()?];
    for pair in rest.chunks(2) {
        let [flag, file] = pair else { return None };
        if flag != "--file" {
            return None;
        }
        names.push(file.to_str()?);
    }
    Some(names)
}

pub(super) fn start(mut args: Vec<OsString>) -> ExitCode {
    let protected = args.get(4).is_some_and(|s| s == "--require-security");
    if protected {
        args.remove(4);
    }
    if args.get(4).is_some_and(|arg| arg == "--plan") {
        return plan::qa::start(&args, plan::qa::Step::Run { protected });
    }
    let Some(request) = parse(&args) else {
        return ExitCode::from(2);
    };
    match run(request, protected, None, Profile::check) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Execução interrompida. {}", stops::describe(&e));
            ExitCode::FAILURE
        }
    }
}

type Check = fn(Profile, &Path, &str) -> io::Result<ResultSet>;

struct Run<'a> {
    root: &'a Path,
    profile: Profile,
    goal: String,
    evidence: Option<String>,
    test: String,
    members: Vec<Member>,
    base: Files,
    selected: Files,
    simulate: Option<Propose>,
    check: Check,
}

fn run(
    request: Request<'_>,
    protected: bool,
    simulate: Option<Propose>,
    check: Check,
) -> io::Result<()> {
    let root = request.root;
    request
        .prepare(|goal| goal.resolve(root), simulate, check)?
        .start(None, protected, None)
}

impl<'a> Request<'a> {
    fn prepare(
        self,
        resolve: impl FnOnce(&Goal<'_>) -> io::Result<(String, Option<String>)>,
        simulate: Option<Propose>,
        check: Check,
    ) -> io::Result<Run<'a>> {
        let members = self.config.members()?;
        let test = project::regular(self.test)?;
        let base = self.profile.snapshot(self.root)?;
        let selected = scope::select(&base, &self.files).map_err(|_| stops::SCOPE.error())?;
        let (goal, evidence) = resolve(&self.goal)?;
        Ok(Run {
            root: self.root,
            profile: self.profile,
            goal,
            evidence,
            test,
            members,
            base,
            selected,
            simulate,
            check,
        })
    }
}

impl Run<'_> {
    fn start(
        &mut self,
        plan: Option<&str>,
        protected: bool,
        selection: Option<selection::Approval>,
    ) -> io::Result<()> {
        // Supervised runs already carry the exact instructions approved in the preview.
        if selection.is_none() {
            let practice = pstack::choose(&self.goal, false);
            for member in &mut self.members {
                member.set_skills(&[], practice, None)?;
            }
        }
        let dir = project::create_run(self.root)?;
        println!("Execução: {}", dir.display());
        let mut report = fs::File::create_new(dir.join("report.txt"))?;
        let started = Instant::now();
        self.describe(&mut report)?;
        let task = self.evidence.as_deref().unwrap_or_default();
        let result = Trace::run(&dir, plan).and_then(|trace| {
            trace
                .dated(self.root, task)
                .observed(selection, &self.members, |trace| {
                    evidence::require(
                        self.check_security(protected, &mut report)?,
                        "A equipa não inclui a revisão de segurança exigida",
                    )?;
                    self.execute(&dir, &mut report, trace, protected)
                })
        });
        if let Err(error) = &result {
            stops::record(&mut report, error)?;
        }
        super::outcome(&mut report, started, result)
    }

    fn check_security(&self, protected: bool, report: &mut fs::File) -> io::Result<bool> {
        if protected {
            writeln!(report, "security_required=true")?;
            if !self.members.iter().any(|m| m.role.id == "security") {
                writeln!(report, "security_status=missing_worker")?;
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn describe(&self, report: &mut impl Write) -> io::Result<()> {
        writeln!(report, "profile={:?}", self.profile)?;
        if let Some(evidence) = &self.evidence {
            report.write_all(evidence.as_bytes())?;
            for name in self.selected.keys() {
                writeln!(report, "file={}", name.display())?;
            }
        }
        for member in &self.members {
            let role = member.role.id;
            writeln!(
                report,
                "{role}={} {} {}",
                member.name, member.adapter.id, member.adapter.provider
            )?;
        }
        writeln!(report, "base_sha256={}", project::digest(&self.base)?)?;
        writeln!(
            report,
            "acceptance_sha256={}",
            project::sha256(self.test.as_bytes())?
        )
    }

    fn verify(&self, path: &Path, files: &Files) -> io::Result<()> {
        if self.profile.snapshot(path)? != *files {
            return Err(Error::other("O código mudou durante a avaliação"));
        }
        Ok(())
    }

    fn assess(
        &self,
        dir: &Path,
        stage: &str,
        files: &Files,
        report: &mut fs::File,
    ) -> io::Result<ResultSet> {
        let profile = self.profile;
        super::assess(
            dir,
            stage,
            files,
            report,
            |path| (self.check)(profile, path, &self.test),
            |path| profile.snapshot(path),
        )
    }

    fn execute(
        &self,
        dir: &Path,
        report: &mut fs::File,
        trace: &mut Trace,
        protected: bool,
    ) -> io::Result<&'static str> {
        let Some((files, patch)) = self.evaluate(dir, report, trace, protected)? else {
            return Ok("already_satisfied");
        };
        review::publish(dir, &files, report, &patch)?;
        Ok("review_required")
    }

    fn evaluate(
        &self,
        dir: &Path,
        report: &mut fs::File,
        trace: &mut Trace,
        protected: bool,
    ) -> io::Result<Option<(Files, String)>> {
        let before = trace.checks("base", || {
            let result = self.assess(dir, "base", &self.base, report)?;
            self.verify(self.root, &self.base)?;
            Ok(result)
        })?;
        if before.satisfied {
            trace.satisfied()?;
            return Ok(None);
        }
        let mut members = self.members.iter();
        let files = self.implement(dir, &mut members, report, trace, protected)?;
        trace.checks("candidate", || {
            self.validate_candidate(dir, &files, report, before.passed)
        })?;
        let patch = self.review(dir, &files, members, report, trace, protected)?;
        Ok(Some((files, patch)))
    }

    fn validate_candidate(
        &self,
        dir: &Path,
        files: &Files,
        report: &mut fs::File,
        baseline: usize,
    ) -> io::Result<()> {
        let after = self.assess(dir, "candidate", files, report)?;
        evidence::require(
            after.satisfied && after.passed == baseline,
            "Critérios da proposta não cumpridos",
        )?;
        self.quality(files, after.passed, report)
    }

    fn implement(
        &self,
        dir: &Path,
        members: &mut std::slice::Iter<Member>,
        report: &mut fs::File,
        trace: &mut Trace,
        protected: bool,
    ) -> io::Result<Files> {
        let context = scope::context(&self.selected);
        for member in members {
            let data = if member.role.id == "product" {
                ""
            } else {
                &context
            };
            if member.role.id == "engineer" {
                return trace.worker(member, |call| {
                    let answer = self.dispatch(call, data, report)?;
                    scope::candidate(&self.base, &self.selected, &answer).map_err(stops::invalid)
                });
            }
            self.decide(dir, member, data, report, trace, protected)?;
        }
        Err(Error::other("Engenheiro em falta"))
    }

    fn decide(
        &self,
        dir: &Path,
        member: &Member,
        context: &str,
        report: &mut fs::File,
        trace: &mut Trace,
        protected: bool,
    ) -> io::Result<()> {
        trace.worker(member, |call| {
            let answer = self.request_review(call, context, report, protected)?;
            dispatch::decision(member, &answer, dir, report)
        })
    }

    fn review(
        &self,
        dir: &Path,
        files: &Files,
        members: std::slice::Iter<Member>,
        report: &mut fs::File,
        trace: &mut Trace,
        protected: bool,
    ) -> io::Result<String> {
        self.verify(&dir.join("base"), &self.base)?;
        let patch = review::diff(dir, &self.base, files)?;
        for member in members {
            self.decide(dir, member, &patch, report, trace, protected)?;
        }
        self.verify(self.root, &self.base)?;
        self.verify(&dir.join("candidate"), files)?;
        Ok(patch)
    }
}

#[cfg(test)]
mod tests;
