pub(super) mod qa;

use super::{Config, Files, Member, Profile, dispatch, github, project, scope, stops};
use std::{
    ffi::OsString,
    fs,
    io::{self, Error, Write},
    path::Path,
    process::ExitCode,
};

pub fn plan(cmd: &str, args: &[OsString]) -> ExitCode {
    if cmd == "qa" {
        return qa::start(args, qa::Step::Generate);
    }
    let Some((root, profile, team, number)) = options(args) else {
        return ExitCode::from(2);
    };
    match prepare(root, profile, team, number) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Planeamento interrompido. {}", stops::describe(&err));
            ExitCode::FAILURE
        }
    }
}

pub(super) fn options(args: &[OsString]) -> Option<(&Path, Profile, Config<'_>, i32)> {
    let [project, root, kind, profile, flag, config, issue, number] = args else {
        return None;
    };
    if [project, kind, issue].map(|s| s.to_str().unwrap_or_default())
        != ["--project", "--profile", "--issue"]
    {
        return None;
    }
    let profile = match profile.to_str()? {
        "rust" => Profile::Rust,
        "node" => Profile::Node,
        _ => return None,
    };
    Some((
        Path::new(root),
        profile,
        Config::parse(flag, config)?,
        github::number(number.to_str()?)?,
    ))
}

pub(super) struct Inputs {
    pub(super) profile: Profile,
    pub(super) base: Files,
    pub(super) issue: github::Issue,
}

impl Inputs {
    fn read(root: &Path, profile: Profile, number: i32) -> io::Result<Self> {
        Ok(Self {
            profile,
            base: profile.snapshot(root)?,
            issue: github::read(root, number)?,
        })
    }

    pub(super) fn header(&self) -> io::Result<String> {
        Ok(format!(
            "profile={:?}\n{}base_sha256={}\n",
            self.profile,
            self.issue.evidence()?,
            project::digest(&self.base)?
        ))
    }

    pub(super) fn verify(&self, root: &Path) -> io::Result<()> {
        let current = Self::read(root, self.profile, self.issue.number)?;
        if self.header()? != current.header()? {
            return Err(Error::other("A issue ou o projeto mudou"));
        }
        Ok(())
    }
}

pub(super) fn member<T: std::borrow::Borrow<Member>>(
    members: impl IntoIterator<Item = T>,
    role: &str,
) -> io::Result<T> {
    members
        .into_iter()
        .find(|m| m.borrow().role.id == role)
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

fn acceptance(product: super::Call<'_>, goal: &str) -> io::Result<String> {
    let criterion = propose(
        product,
        goal,
        "Return APPROVE on line one and one observable acceptance criterion on line two (up to 1000 UTF-8 bytes). If unclear return REQUEST_CHANGES.",
        "",
    )?;
    dispatch::approved_note(&criterion)
        .map(str::to_owned)
        .ok_or_else(|| stops::refusal(&criterion, "product"))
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
        &inputs.issue.goal,
        "Return APPROVE then the smallest set of eligible paths, one exact path per line. No bullets or explanation. If blocked return REQUEST_CHANGES.",
        &format!("Acceptance criterion: {criterion}\nEligible paths:\n{names}"),
    )?;
    save(root, dir, inputs, criterion, &answer)
}

fn prepare(root: &Path, profile: Profile, team: Config<'_>, number: i32) -> io::Result<()> {
    let mut members = team.members()?.into_iter();
    let product = member(&mut members, "product")?;
    let mut architect = member(members, "architect")?;
    let inputs = Inputs::read(root, profile, number)?;
    architect.set_skills(&[], inputs.practice(false), None)?;
    execute(root, &inputs, &product, &architect, None)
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
    super::Trace::plan(root, &dir, &inputs.issue)?.observed(
        selection,
        [product, architect],
        |trace| {
            let criterion = trace.worker(product, |call| acceptance(call, &inputs.issue.goal))?;
            let digest = trace.worker(architect, |call| {
                architecture(call, inputs, &criterion, &names, root, &dir)
            })?;
            trace.output(&digest);
            Ok(())
        },
    )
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
    let mut plan = format!("{}criterion={criterion}\n", inputs.header()?);
    for name in files {
        plan.push_str(&format!("file={name}\n"));
    }
    let digest = project::sha256(plan.as_bytes())?;
    let path = dir.join("plan.txt");
    fs::File::create_new(&path)?.write_all(plan.as_bytes())?;
    println!("Plano: {}\nplan_sha256={digest}", path.display());
    Ok(digest)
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
