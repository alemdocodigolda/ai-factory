pub(super) mod qa;

use super::evidence::{field, require};
use super::{Config, Files, Member, Profile, dispatch, github, local_task, project, scope, stops};
use std::{
    ffi::OsString,
    fs,
    io::{self, Error, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    process::ExitCode,
};

pub fn plan(cmd: &str, args: &[OsString]) -> ExitCode {
    if cmd == "task" {
        return local_task::check(args).unwrap_or_else(|| {
            eprintln!("{}", local_task::USAGE);
            ExitCode::from(2)
        });
    }
    if cmd == "qa" {
        return qa::start(args, qa::Step::Generate);
    }
    let Some((root, profile, team, source)) = options(args) else {
        return ExitCode::from(2);
    };
    match prepare(root, profile, team, source) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Planeamento interrompido. {}", stops::describe(&err));
            ExitCode::FAILURE
        }
    }
}

pub(super) enum Source<'a> {
    Issue(i32),
    Local(&'a str),
}

impl<'a> Source<'a> {
    fn parse(selector: &OsString, value: &'a OsString) -> Option<Self> {
        let id = value.to_str()?;
        match selector.to_str()? {
            "--issue" => Some(Self::Issue(github::number(id)?)),
            "--local-task" if local_task::valid_id(id) => Some(Self::Local(id)),
            _ => None,
        }
    }
}

pub(super) fn options(args: &[OsString]) -> Option<(&Path, Profile, Config<'_>, Source<'_>)> {
    let [project, root, kind, profile, flag, config, selector, id] = args else {
        return None;
    };
    if project != "--project" || kind != "--profile" {
        return None;
    }
    Some((
        Path::new(root),
        Profile::parse(profile.to_str()?)?,
        Config::parse(flag, config)?,
        Source::parse(selector, id)?,
    ))
}

pub(super) enum Task {
    Issue(github::Issue),
    Local {
        id: String,
        goal: String,
        criteria: Vec<String>,
        proof: String,
    },
}

pub(super) struct Inputs {
    pub(super) profile: Profile,
    pub(super) base: Files,
    pub(super) task: Task,
}

impl Inputs {
    fn read(root: &Path, profile: Profile, number: i32) -> io::Result<Self> {
        Ok(Self {
            profile,
            base: profile.snapshot(root)?,
            task: Task::Issue(github::read(root, number)?),
        })
    }

    pub(super) fn local(root: &Path, profile: Profile, id: &str) -> io::Result<Self> {
        let (text, proof) = local_task::load(root, profile, id)?;
        let base = profile.snapshot(root)?;
        require(
            project::digest(&base)? == field(&proof, "base_sha256")?,
            "A base da tarefa mudou",
        )?;
        let goal = field(&text, "goal")?.to_owned();
        let criteria = text
            .lines()
            .filter_map(|line| line.split_once('='))
            .filter(|(key, _)| key.starts_with("CA-"))
            .map(|(key, _)| key.to_owned())
            .collect();
        Ok(Self {
            profile,
            base,
            task: Task::Local {
                id: id.into(),
                goal,
                criteria,
                proof,
            },
        })
    }

    fn goal(&self) -> &str {
        match &self.task {
            Task::Issue(issue) => &issue.goal,
            Task::Local { goal, .. } => goal,
        }
    }

    fn issue(&self) -> io::Result<&github::Issue> {
        match &self.task {
            Task::Issue(issue) => Ok(issue),
            Task::Local { .. } => Err(Error::other("A etapa requer um plano de uma issue")),
        }
    }

    pub(super) fn header(&self) -> io::Result<String> {
        match &self.task {
            Task::Local { proof, .. } => Ok(proof.clone()),
            Task::Issue(issue) => Ok(format!(
                "profile={:?}\n{}base_sha256={}\n",
                self.profile,
                issue.evidence()?,
                project::digest(&self.base)?
            )),
        }
    }

    fn plan_header(&self, dir: &Path) -> io::Result<String> {
        let mut header = self.header()?;
        if matches!(self.task, Task::Local { .. }) {
            header.push_str(&format!("plan_id={}\n", super::stages::id(dir)?));
        }
        Ok(header)
    }

    pub(super) fn verify(&self, root: &Path) -> io::Result<()> {
        let current = match &self.task {
            Task::Issue(issue) => Self::read(root, self.profile, issue.number)?.header()?,
            Task::Local { id, .. } => local_task::load(root, self.profile, id)?.1,
        };
        if self.header()? != current {
            return Err(stops::APPROVAL.error());
        }
        Ok(())
    }
}

pub(super) fn member<'a>(members: &'a [Member], role: &str) -> io::Result<&'a Member> {
    members
        .iter()
        .find(|m| m.role.id == role)
        .ok_or_else(|| Error::other(format!("Função em falta: {role}")))
}

fn propose(
    call: super::Call<'_>,
    goal: &str,
    instructions: &str,
    context: &str,
) -> io::Result<String> {
    let prompt = call.member.prompt(goal, instructions, context);
    call.ask(None, &prompt, None).map_err(stops::provider)
}

fn proposed_files<'a>(base: &Files, answer: &'a str) -> io::Result<Vec<&'a str>> {
    let paths = answer
        .strip_prefix("APPROVE\n")
        .ok_or_else(|| stops::refusal(answer, "architect"))?;
    if paths.len() > 32768 {
        return Err(stops::INVALID.error());
    }
    let names = paths.split('\n').collect::<Vec<_>>();
    scope::select(base, &names).map_err(|_| stops::SCOPE.error())?;
    Ok(names)
}

fn acceptance(product: super::Call<'_>, root: &Path, inputs: &Inputs) -> io::Result<String> {
    let criterion = propose(
        product,
        inputs.goal(),
        "Return APPROVE on line one and one observable acceptance criterion on line two (up to 1000 UTF-8 bytes). If unclear return REQUEST_CHANGES.",
        "",
    )?;
    let note =
        dispatch::approved_note(&criterion).ok_or_else(|| stops::refusal(&criterion, "product"))?;
    if matches!(inputs.task, Task::Local { .. }) {
        inputs.verify(root)?;
    }
    Ok(note.to_owned())
}

fn architecture(
    architect: super::Call<'_>,
    inputs: &Inputs,
    criterion: &str,
    names: &str,
    root: &Path,
    dir: &Path,
) -> io::Result<String> {
    let answer = propose(
        architect,
        inputs.goal(),
        "Return APPROVE then the smallest set of eligible paths, one exact path per line. No bullets or explanation. If blocked return REQUEST_CHANGES.",
        &format!("Acceptance criterion: {criterion}\nEligible paths:\n{names}"),
    )?;
    save(root, dir, inputs, criterion, &answer)
}

fn prepare(root: &Path, profile: Profile, team: Config<'_>, source: Source<'_>) -> io::Result<()> {
    let members = team.members()?;
    let product = member(&members, "product")?;
    let architect = member(&members, "architect")?;
    let inputs = match source {
        Source::Issue(n) => Inputs::read(root, profile, n)?,
        Source::Local(id) => Inputs::local(root, profile, id)?,
    };
    execute(root, &inputs, product, architect, None)
}

pub(super) fn execute(
    root: &Path,
    inputs: &Inputs,
    product: &Member,
    architect: &Member,
    selection: Option<super::selection::Approval>,
) -> io::Result<()> {
    let names = scope::inventory(&inputs.base)?;
    let dir = project::create_run(root)?;
    let mut trace = super::Trace::plan(root, &dir, &inputs.header()?)?.selected(selection)?;
    let criterion = trace.worker(product, |call| acceptance(call, root, inputs))?;
    let digest = trace.worker(architect, |call| {
        architecture(call, inputs, &criterion, &names, root, &dir)
    })?;
    trace.output(&digest);
    Ok(())
}

fn save(
    root: &Path,
    dir: &Path,
    inputs: &Inputs,
    criterion: &str,
    answer: &str,
) -> io::Result<String> {
    let files = proposed_files(&inputs.base, answer)?;
    inputs.verify(root)?;
    let mut plan = format!("{}criterion={criterion}\n", inputs.plan_header(dir)?);
    for name in files {
        plan.push_str(&format!("file={name}\n"));
    }
    let digest = project::sha256(plan.as_bytes())?;
    let path = dir.join("plan.txt");
    save_private(&path, &plan)?;
    println!("Plano: {}\nplan_sha256={digest}", path.display());
    Ok(digest)
}

fn save_private(path: &Path, text: &str) -> io::Result<()> {
    fs::File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?
        .write_all(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_bounded_selection_of_distinct_existing_sources_is_valid() {
        let files = Files::from([
            ("src/a.rs".into(), "a".into()),
            ("src/b.rs".into(), "b".into()),
        ]);
        for bad in [
            "",
            "REQUEST_CHANGES",
            "APPROVE\n",
            "APPROVE\nsrc/a.rs\nsrc/a.rs",
            "APPROVE\n../file",
            "APPROVE\nsrc/c.rs",
            "APPROVE\nsrc/a.rs\n",
        ] {
            assert!(proposed_files(&files, bad).is_err());
        }
        let limit = format!("src/{}", "a".repeat(32764));
        let oversized = format!("{limit}z");
        let files = Files::from([
            (limit.clone().into(), "a".into()),
            (oversized.clone().into(), "a".into()),
        ]);
        assert!(proposed_files(&files, &format!("APPROVE\n{limit}")).is_ok());
        assert!(proposed_files(&files, &format!("APPROVE\n{oversized}")).is_err());
    }
    #[test]
    fn inventory_filters_uneditable_files_and_limits_the_whole_listing() {
        let mut files = Files::from([
            ("src/protected.rs".into(), "#[test]".into()),
            ("tests/a.rs".into(), "private".into()),
            ("src/big.rs".into(), "x".repeat(32769)),
            ("src/.env".into(), "private".into()),
        ]);
        assert!(scope::inventory(&files).is_err());
        files.insert("src/z.rs".into(), "private".into());
        files.insert("src/a.rs".into(), "secret".into());
        assert_eq!(scope::inventory(&files).unwrap(), "src/a.rs\nsrc/z.rs");
        let mut limit = Files::from([(format!("src/{}", "a".repeat(32764)).into(), "x".into())]);
        assert_eq!(scope::inventory(&limit).unwrap().len(), 32768);
        limit.insert("src/b.rs".into(), "b".into());
        assert!(scope::inventory(&limit).is_err());
    }
}
