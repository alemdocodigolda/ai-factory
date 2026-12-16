use super::*;
use crate::bootstrap::team::{Config, Goal, github, plan::qa, scope};

pub(in crate::bootstrap::team) enum Job<'a> {
    Plan(plan::Inputs, Vec<Member>),
    Qa(qa::Plan, PathBuf, Vec<Member>),
    Run(Run<'a>, Option<&'a str>, bool),
}

fn issue(root: &Path, number: i32, file: Option<&Path>) -> io::Result<github::Issue> {
    let file = file.ok_or(Error::other("issue_file"))?;
    let text = project::regular(file)?;
    let revision = github::git(root, &["rev-parse", "HEAD"])?;
    let remote = github::git(root, &["remote", "get-url", "--all", "origin"])?;
    let slug = github::repository(&remote).ok_or(Error::other("origin"))?;
    github::parse(&text, slug, &revision, number)
}

fn inputs(
    root: &Path,
    profile: Profile,
    number: i32,
    file: Option<&Path>,
) -> io::Result<plan::Inputs> {
    Ok(plan::Inputs {
        profile,
        base: profile.snapshot(root)?,
        task: plan::Task::Issue(issue(root, number, file)?),
    })
}

fn participants(team: Config<'_>, stage: &str) -> io::Result<Vec<Member>> {
    let mut members = team.members()?;
    members.retain(|m| eligibility::scope(stage, m.role.id).is_some());
    let count = if stage == "plan" { 2 } else { 1 };
    require(members.len() == count, "missing_role")?;
    Ok(members)
}

fn local_plan(
    root: &Path,
    id: &str,
    file: Option<&Path>,
    stage: &str,
) -> io::Result<(qa::Record, qa::Plan)> {
    let record = qa::Record::open(root, id)?;
    let plan = if record.is_local() {
        require(stage == "qa" && file.is_none(), "unexpected_issue")?;
        record.local(root, id)?
    } else {
        record.bind(inputs(root, record.profile, record.number()?, file)?)?
    };
    Ok((record, plan))
}

fn planning<'a>(cmd: &'a [OsString], file: Option<&Path>) -> io::Result<(&'a Path, Job<'a>)> {
    let (root, profile, team, source) = plan::options(cmd).ok_or(Error::other("plan_options"))?;
    let data = match source {
        plan::Source::Issue(n) => inputs(root, profile, n, file)?,
        plan::Source::Local(id) => {
            require(file.is_none(), "unexpected_issue")?;
            plan::Inputs::local(root, profile, id)?
        }
    };
    scope::inventory(&data.base)?;
    Ok((root, Job::Plan(data, participants(team, "plan")?)))
}

fn planned<'a>(
    stage: &str,
    cmd: &'a [OsString],
    file: Option<&Path>,
    protected: bool,
) -> io::Result<(&'a Path, Job<'a>)> {
    let (root, team, id, approval) = qa::options(cmd).ok_or(Error::other("plan_options"))?;
    let (record, plan) = local_plan(root, id, file, stage)?;
    let job = if stage == "qa" {
        generation(team, approval, record, plan)?
    } else {
        let test = record.test(approval)?;
        Job::Run(
            plan.execution(root, team.members()?, test, approval)?,
            Some(id),
            protected,
        )
    };
    Ok((root, job))
}

fn generation<'a>(
    team: Config<'_>,
    approval: &str,
    record: qa::Record,
    plan: qa::Plan,
) -> io::Result<Job<'a>> {
    record.approve(approval)?;
    qa::Plan::vacant(&record.path)?;
    Ok(Job::Qa(plan, record.path, participants(team, "qa")?))
}

fn manual<'a>(
    cmd: &'a [OsString],
    file: Option<&Path>,
    protected: bool,
) -> io::Result<(&'a Path, Job<'a>)> {
    let request = super::super::parse(cmd).ok_or(Error::other("run_options"))?;
    let root = request.root;
    let profile = request.profile;
    let resolve = |goal: &Goal<'_>| match (goal, file) {
        (Goal::Text(_), None) => goal.resolve(root),
        (Goal::Local(id), None) => super::super::local_task::input(root, profile, id)
            .map(|(goal, evidence)| (goal, Some(evidence))),
        (Goal::Issue(n), _) => {
            let item = issue(root, *n, file)?;
            let evidence = item.evidence()?;
            Ok((item.goal, Some(evidence)))
        }
        _ => Err(Error::other("unexpected_issue")),
    };
    let run = request.prepare(resolve, None, Profile::check)?;
    Ok((root, Job::Run(run, None, protected)))
}

impl<'a> Job<'a> {
    pub(super) fn read(
        stage: &str,
        cmd: &'a [OsString],
        file: Option<&Path>,
        protected: bool,
    ) -> io::Result<(&'a Path, Self)> {
        match stage {
            "plan" => planning(cmd, file),
            "run" if !cmd.get(4).is_some_and(|s| s == "--plan") => manual(cmd, file, protected),
            "qa" | "run" => planned(stage, cmd, file, protected),
            _ => Err(Error::other("stage")),
        }
    }
    pub(in crate::bootstrap::team) fn members(&self) -> &[Member] {
        match self {
            Self::Plan(_, team) | Self::Qa(_, _, team) => team,
            Self::Run(run, _, _) => &run.members,
        }
    }
    pub(in crate::bootstrap::team) fn profile(&self) -> Profile {
        match self {
            Self::Plan(i, _) => i.profile,
            Self::Qa(q, _, _) => q.inputs.profile,
            Self::Run(r, _, _) => r.profile,
        }
    }
    pub(super) fn check_limit(&self, cap: usize) -> io::Result<()> {
        let allowed = match self {
            Self::Qa(q, ..) if matches!(q.inputs.task, plan::Task::Local { .. }) => cap == 1,
            _ => self.members().len() <= cap,
        };
        require(allowed, "call_limit")
    }

    pub(super) fn fingerprint(&self) -> io::Result<String> {
        match self {
            Self::Plan(i, _) => i.header(),
            Self::Qa(q, _, _) => Ok(format!("{}{}", q.inputs.header()?, q.digest)),
            Self::Run(r, _, protected) => {
                if *protected {
                    require(
                        r.members.iter().any(|m| m.role.id == "security"),
                        "security",
                    )?;
                }
                Ok(format!(
                    "{}\n{}\n{}\n{}\n{}\n{}",
                    protected,
                    project::sha256(r.goal.as_bytes())?,
                    project::digest(&r.base)?,
                    project::digest(&r.selected)?,
                    project::sha256(r.test.as_bytes())?,
                    r.evidence.as_deref().unwrap_or_default()
                ))
            }
        }
    }
}
