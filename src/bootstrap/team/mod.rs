pub(super) mod board;
pub(super) mod chain;
mod checks;
pub(super) mod delivery;
pub(super) mod discover;
mod dispatch;
pub(super) mod eligibility;
mod evidence;
pub mod feedback;
mod github;
pub mod local_task;
pub(super) mod plan;
pub(super) mod preview;
mod quality;
pub(super) mod replay;
mod retry;
mod scope;
pub(super) mod selection;
pub mod setup;
mod stages;
pub(super) mod stops;
use stages::{Call, Trace};

use super::{Adapter, Files, Propose, ResultSet, project, review, roles};
use checks::Profile;
use retry::Refusal;
use scope::Member;
use std::{
    cell::RefCell,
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

    fn text(&self) -> io::Result<String> {
        match self {
            Self::File(path) => project::regular(path),
            Self::Preset(config) => Ok(config.clone()),
        }
    }

    fn members(&self) -> io::Result<Vec<Member>> {
        scope::team(&self.text()?)
    }
}

struct Request<'a> {
    root: &'a Path,
    config: Config<'a>,
    test: &'a Path,
    profile: Profile,
    files: Vec<&'a str>,
    created: Vec<&'a str>,
    goal: Goal<'a>,
}

const MAX_GOAL_BYTES: usize = 2000;

enum Goal<'a> {
    Text(&'a str),
    Issue(i32),
    Local(&'a str),
}

impl Goal<'_> {
    fn resolve(&self, root: &Path) -> io::Result<(String, Option<String>)> {
        match self {
            Self::Text(text) => Ok((text.to_string(), None)),
            Self::Local(_) => Err(stops::APPROVAL.error()),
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
    if let [files @ .., flag] = others
        && flag == "--local-task"
    {
        return Some((files, Goal::Local(value)));
    }
    let text = value.trim();
    (!matches!(text, "--issue" | "--local-task") && (1..=MAX_GOAL_BYTES).contains(&text.len()))
        .then_some((others, Goal::Text(text)))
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
    let (files, created) = paths(first, others)?;
    Some(Request {
        root: Path::new(root),
        config: Config::parse(team, config)?,
        test,
        profile: Profile::from_test(test)?,
        files,
        created,
        goal,
    })
}

type Paths<'a> = (Vec<&'a str>, Vec<&'a str>);

fn paths<'a>(first: &'a OsString, rest: &'a [OsString]) -> Option<Paths<'a>> {
    let mut files = vec![first.to_str()?];
    let mut created = Vec::new();
    for pair in rest.chunks(2) {
        let [flag, file] = pair else { return None };
        let list = match flag.to_str()? {
            "--file" => &mut files,
            "--create" => &mut created,
            _ => return None,
        };
        list.push(file.to_str()?);
    }
    Some((files, created))
}

/// Choices that apply to the whole run, given right after the team.
#[derive(Clone, Copy, Default)]
pub(super) struct Mode {
    protected: bool,
    retry: bool,
}

impl Mode {
    fn take(args: &mut Vec<OsString>) -> Self {
        let mut flag = |name: &str| {
            let given = args.get(4).is_some_and(|arg| arg == name);
            if given {
                args.remove(4);
            }
            given
        };
        Self {
            protected: flag("--require-security"),
            retry: flag("--retry"),
        }
    }
}

pub(super) fn start(mut args: Vec<OsString>) -> ExitCode {
    let mode = Mode::take(&mut args);
    if args.get(4).is_some_and(|arg| arg == "--plan") {
        return plan::qa::start(&args, plan::qa::Step::Run(mode));
    }
    let Some(request) = parse(&args) else {
        return ExitCode::from(2);
    };
    match run(request, mode, None, Profile::check) {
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
    // Why the current attempt was refused, then the refusal the next one corrects.
    refusal: RefCell<Refusal>,
    previous: Option<Refusal>,
    // Read-only context for a part of a chain, and the finished parts for its last review.
    reference: String,
    assembled: Option<Files>,
}

fn run(
    request: Request<'_>,
    mode: Mode,
    simulate: Option<Propose>,
    check: Check,
) -> io::Result<()> {
    let root = request.root;
    request
        .prepare(|goal| goal.resolve(root), simulate, check)?
        .attempt(None, mode)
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
        let selected = self
            .profile
            .scope(&base, &self.files, &self.created)
            .map_err(|_| stops::SCOPE.error())?;
        let endings = ['\r', '\n'];
        if matches!(self.goal, Goal::Local(_))
            && selected
                .values()
                .any(|source| source.trim_end_matches(endings) == test.trim_end_matches(endings))
        {
            return Err(stops::SCOPE.error());
        }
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
            refusal: RefCell::default(),
            previous: None,
            reference: String::new(),
            assembled: None,
        })
    }
}

impl Run<'_> {
    fn start(
        &self,
        plan: Option<&str>,
        protected: bool,
        selection: Option<selection::Approval>,
    ) -> io::Result<()> {
        let dir = project::create_run(self.root)?;
        println!("Execução: {}", dir.display());
        let mut report = fs::File::create_new(dir.join("report.txt"))?;
        let started = Instant::now();
        self.describe(&mut report)?;
        let task = self.evidence.as_deref().unwrap_or_default();
        let result = self
            .check_security(protected, &mut report)
            .and_then(|ready| {
                evidence::require(ready, "A equipa não inclui a revisão de segurança exigida")
            })
            .and_then(|_| Trace::run(&dir, plan))
            .map(|trace| trace.dated(self.root, task))
            .and_then(|trace| trace.selected(selection))
            .and_then(|mut trace| self.execute(&dir, &mut report, &mut trace, protected))
            .or_else(|error| self.keep(&dir).and(Err(error)));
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

    fn describe_scope(&self, report: &mut impl Write) -> io::Result<()> {
        for name in self.selected.keys() {
            let known = self.base.contains_key(name);
            let key = if known { "file" } else { "create" };
            writeln!(report, "{key}={}", name.display())?;
        }
        Ok(())
    }

    fn describe_team(&self, report: &mut impl Write) -> io::Result<()> {
        for member in &self.members {
            let role = member.role.id;
            writeln!(
                report,
                "{role}={} {} {}",
                member.name, member.adapter.id, member.adapter.provider
            )?;
        }
        Ok(())
    }

    fn describe(&self, report: &mut impl Write) -> io::Result<()> {
        writeln!(report, "profile={:?}", self.profile)?;
        if let Some(evidence) = &self.evidence {
            report.write_all(evidence.as_bytes())?;
            self.describe_scope(report)?;
        }
        if let Some(refusal) = &self.previous {
            refusal.describe(report)?;
        }
        self.describe_team(report)?;
        writeln!(report, "base_sha256={}", project::digest(&self.base)?)?;
        writeln!(
            report,
            "acceptance_sha256={}",
            project::sha256(self.test.as_bytes())?
        )
    }

    fn verify(&self, path: &Path, files: &Files) -> io::Result<()> {
        if path == self.root
            && let Some(text) = self.evidence.as_deref().filter(|s| local_task::marked(s))
        {
            local_task::current(path, self.profile, text).map_err(|_| stops::APPROVAL.error())?;
        }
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
        let after = self
            .assess(dir, "candidate", files, report)
            .map_err(|error| self.failed(error))?;
        self.met(after.satisfied)?;
        evidence::require(
            after.passed == baseline,
            "O número de testes do projeto mudou",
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
        if let Some(files) = &self.assembled {
            members.find(|member| member.role.id == "engineer");
            return Ok(files.clone());
        }
        let context = scope::task_context(&self.base, &self.selected) + &self.reference;
        for member in members {
            let data = if member.role.id == "product" {
                ""
            } else {
                &context
            };
            if member.role.id == "engineer" {
                let previous = self.previous.as_ref().map(Refusal::context);
                let data = format!("{data}{}", previous.unwrap_or_default());
                return trace.worker(member, |call| {
                    let answer = self.dispatch(call, &data, report)?;
                    self.replied(&answer);
                    scope::edits(&self.base, &self.selected, &answer)
                        .map_err(|error| self.unusable(error))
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
            if member.role.id == "reviewer" {
                self.reviewed(&answer);
            }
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
