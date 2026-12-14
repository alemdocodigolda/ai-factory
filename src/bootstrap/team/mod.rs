mod checks;
pub(super) mod delivery;
mod dispatch;
mod github;
pub(super) mod plan;
mod scope;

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

pub(super) fn start(args: &[OsString]) -> ExitCode {
    let Some(request) = parse(args) else {
        return ExitCode::from(2);
    };
    match run(request, Adapter::propose, Profile::check) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Execução interrompida. {e}");
            ExitCode::FAILURE
        }
    }
}

type Check = fn(Profile, &Path, &str) -> io::Result<ResultSet>;

struct Run<'a> {
    request: Request<'a>,
    goal: String,
    evidence: Option<String>,
    test: String,
    members: Vec<Member>,
    base: Files,
    selected: Files,
    ask: Propose,
    check: Check,
}

fn run(request: Request<'_>, ask: Propose, check: Check) -> io::Result<()> {
    let members = request.config.members()?;
    let test = project::regular(request.test)?;
    let base = request.profile.snapshot(request.root)?;
    let selected = scope::select(&base, &request.files)?;
    let (goal, evidence) = request.goal.resolve(request.root)?;
    let dir = project::create_run(request.root)?;
    println!("Execução: {}", dir.display());
    let run = Run {
        request,
        goal,
        evidence,
        test,
        members,
        base,
        selected,
        ask,
        check,
    };
    run.record(&dir)
}

impl Run<'_> {
    fn record(&self, dir: &Path) -> io::Result<()> {
        let mut report = fs::File::create_new(dir.join("report.txt"))?;
        let started = Instant::now();
        self.describe(&mut report)?;
        let result = self.execute(dir, &mut report);
        super::outcome(&mut report, started, result)
    }

    fn describe(&self, report: &mut fs::File) -> io::Result<()> {
        writeln!(report, "profile={:?}", self.request.profile)?;
        if let Some(evidence) = &self.evidence {
            report.write_all(evidence.as_bytes())?;
            for name in &self.request.files {
                writeln!(report, "file={name}")?;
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
        if self.request.profile.snapshot(path)? != *files {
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
        let profile = self.request.profile;
        super::assess(
            dir,
            stage,
            files,
            report,
            |path| (self.check)(profile, path, &self.test),
            |path| profile.snapshot(path),
        )
    }

    fn execute(&self, dir: &Path, report: &mut fs::File) -> io::Result<&'static str> {
        let before = self.assess(dir, "base", &self.base, report)?;
        self.verify(self.request.root, &self.base)?;
        if before.satisfied {
            return Ok("already_satisfied");
        }
        let mut members = self.members.iter();
        let files = self.implement(dir, &mut members, report)?;
        let after = self.assess(dir, "candidate", &files, report)?;
        if !after.satisfied || after.passed != before.passed {
            return Err(Error::other("Critérios da proposta não cumpridos"));
        }
        self.review(dir, &files, members, report)?;
        Ok("review_required")
    }

    fn implement(
        &self,
        dir: &Path,
        members: &mut std::slice::Iter<Member>,
        report: &mut fs::File,
    ) -> io::Result<Files> {
        let context = scope::context(&self.selected);
        for member in members {
            let data = if member.role.id == "product" {
                ""
            } else {
                &context
            };
            let answer = self.dispatch(member, data, report)?;
            if member.role.id == "engineer" {
                return scope::candidate(&self.base, &self.selected, &answer);
            }
            dispatch::decision(member, &answer, dir, report)?;
        }
        Err(Error::other("Engenheiro em falta"))
    }

    fn review(
        &self,
        dir: &Path,
        files: &Files,
        members: std::slice::Iter<Member>,
        report: &mut fs::File,
    ) -> io::Result<()> {
        self.verify(&dir.join("base"), &self.base)?;
        let patch = review::diff(dir, &self.base, files)?;
        for member in members {
            let answer = self.dispatch(member, &patch, report)?;
            dispatch::decision(member, &answer, dir, report)?;
        }
        self.verify(self.request.root, &self.base)?;
        self.verify(&dir.join("candidate"), files)?;
        review::publish(dir, files, report, &patch)
    }
}

#[cfg(test)]
mod tests;
