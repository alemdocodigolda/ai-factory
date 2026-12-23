//! Runs the parts of one approved plan in order. The only state is the evidence on disk, so an
//! interrupted chain continues at the first part without an accepted run.
mod plan;

use super::{
    Check, Config, Files, Member, Mode, Profile, Propose, Run, board, eligibility,
    evidence::{bounded, field, open_regular, read_report, require},
    project, review, scope, stops,
};
use plan::Plan;
use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, Error},
    path::{Path, PathBuf},
    process::ExitCode,
};

const MAX_PLAN: u64 = 16384;
const MAX_PATCH: usize = 65536;

type Probe = fn(Profile, &Path, &str) -> io::Result<bool>;

/// How a chain reaches the workers and the checks. Tests replace all three.
#[derive(Clone, Copy)]
struct Hooks {
    simulate: Option<Propose>,
    check: Check,
    probe: Probe,
}

fn probe(profile: Profile, root: &Path, test: &str) -> io::Result<bool> {
    profile.acceptance(profile.snapshot(root)?, test, None)
}

struct Chain<'a> {
    root: &'a Path,
    profile: Profile,
    base: Files,
    team: String,
    plan: Plan,
    tests: Vec<String>,
    whole: String,
    digest: String,
    hooks: Hooks,
}

pub(in crate::bootstrap) fn start(args: &[OsString]) -> ExitCode {
    let [project, root, flag, team, key, path, rest @ ..] = args else {
        return ExitCode::from(2);
    };
    let approval = match rest {
        [] => None,
        [approve, digest] if approve == "--approve" => Some(digest),
        _ => return ExitCode::from(2),
    };
    let Some(config) =
        Config::parse(flag, team).filter(|_| project == "--project" && key == "--plan")
    else {
        return ExitCode::from(2);
    };
    let hooks = Hooks {
        simulate: None,
        check: Profile::check,
        probe,
    };
    let chain = Chain::read(Path::new(root), &config, Path::new(path), hooks);
    let result = chain.and_then(|chain| match approval {
        None => chain.describe(),
        Some(digest) => {
            require(
                digest == chain.digest.as_str(),
                "O plano, os testes, a equipa ou o projeto mudaram. Reveja o plano outra vez.",
            )?;
            chain.run()
        }
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Encadeamento interrompido. {error}");
            ExitCode::FAILURE
        }
    }
}

fn bind(bytes: &mut Vec<u8>, text: &str) {
    bytes.extend(text.len().to_le_bytes());
    bytes.extend(text.as_bytes());
}

fn after_engineer(members: &[Member]) -> usize {
    let mut rest = members.iter().skip_while(|m| m.role.id != "engineer");
    rest.next();
    rest.count()
}

fn independent(members: &[Member]) -> bool {
    let provider = |role| {
        let found = members.iter().find(|m| m.role.id == role);
        found.map(|m| m.adapter.provider)
    };
    provider("engineer") != provider("reviewer")
}

impl<'a> Chain<'a> {
    fn read(root: &'a Path, config: &Config<'_>, path: &Path, hooks: Hooks) -> io::Result<Self> {
        let text = bounded(&open_regular(path, File::options().read(true))?, MAX_PLAN)?;
        let plan = Plan::parse(&text)?;
        let folder = path.parent().unwrap_or(Path::new(""));
        let profile = Profile::from_test(Path::new(&plan.test))
            .ok_or(Error::other("Use testes .rs ou .mjs."))?;
        let load = |name: &String| {
            require(
                Profile::from_test(Path::new(name)) == Some(profile),
                "Use a mesma linguagem em todos os testes.",
            )?;
            project::regular(&folder.join(name))
        };
        let tests = plan.parts.iter().map(|part| load(&part.test));
        let tests = tests.collect::<io::Result<Vec<_>>>()?;
        let whole = load(&plan.test)?;
        let team = config.text()?;
        require(
            independent(&scope::team(&team)?),
            "Quem escreve e quem revê têm de ser de fornecedores diferentes.",
        )?;
        let base = profile.snapshot(root)?;
        plan.validate(profile, &base)?;
        require(
            (0..plan::MAX_PARTS).all(|i| !base.contains_key(&kept_test(profile, i))),
            "O projeto já usa o nome reservado tests/factory_part_.",
        )?;
        let mut chain = Self {
            root,
            profile,
            base,
            team,
            plan,
            tests,
            whole,
            digest: String::new(),
            hooks,
        };
        chain.digest = chain.seal(&text)?;
        Ok(chain)
    }

    // The approval covers everything a worker can receive and everything that judges the result.
    fn seal(&self, plan: &str) -> io::Result<String> {
        let mut bytes = b"chain-v1".to_vec();
        bind(&mut bytes, &self.root.canonicalize()?.to_string_lossy());
        bind(&mut bytes, &project::digest(&self.base)?);
        bind(&mut bytes, include_str!("dispatch.rs"));
        for text in [plan, &self.team, &self.whole]
            .into_iter()
            .chain(self.tests.iter().map(String::as_str))
        {
            bind(&mut bytes, text);
        }
        project::sha256(&bytes)
    }

    fn max_calls(&self, members: &[Member]) -> usize {
        2 * self.plan.parts.len() * members.len() + after_engineer(members)
    }

    fn describe(&self) -> io::Result<()> {
        let members = scope::team(&self.team)?;
        for (index, part) in self.plan.parts.iter().enumerate() {
            println!(
                "part={:02} edit={} create={} read={}",
                index + 1,
                part.edit.join(","),
                part.create.join(","),
                part.read.join(",")
            );
        }
        for member in &members {
            let route = eligibility::destination(member.adapter).unwrap_or("-");
            let data = eligibility::scope("run", member.role.id).unwrap_or("-");
            println!("{}={} {route} {data}", member.role.id, member.name);
        }
        println!(
            "parts={} max_calls={}\nreview_sha256={}",
            self.plan.parts.len(),
            self.max_calls(&members),
            self.digest
        );
        Ok(())
    }

    fn dir(&self) -> io::Result<PathBuf> {
        Ok(project::factory_dir(self.root)?.join(format!("chain-{}", self.digest)))
    }

    fn run(&self) -> io::Result<()> {
        let dir = self.dir()?;
        if !dir.exists() {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new().mode(0o700).create(&dir)?;
        }
        let lock = File::create(dir.join("lock"))?;
        lock.try_lock()
            .map_err(|_| Error::other("Este plano já está a correr."))?;
        if !dir.join("00").exists() {
            self.preflight()?;
        }
        let mut files = self.base.clone();
        for index in 0..self.plan.parts.len() {
            let at = step(&dir, self.profile, index, &files)?;
            files = self.advance(index, &at, &files)?;
            println!("Parte {:02} concluída.", index + 1);
        }
        let last = self.plan.parts.len();
        step(&dir, self.profile, last, &files)?;
        self.finish(self.product(&files))
    }

    // A test that already passes, or does not compile, could never show that a part worked.
    fn preflight(&self) -> io::Result<()> {
        let names = self.plan.parts.iter().map(|part| &part.test);
        let whole = (&self.plan.test, &self.whole);
        for (name, test) in names.zip(&self.tests).chain([whole]) {
            let passes = (self.hooks.probe)(self.profile, self.root, test)
                .map_err(|error| Error::other(format!("O teste {name} não é válido. {error}")))?;
            if passes {
                return Err(Error::other(format!(
                    "O teste {name} já passa no projeto atual."
                )));
            }
        }
        Ok(())
    }

    // The accumulated copy keeps earlier tests in its suite. The final change leaves them out.
    fn product(&self, files: &Files) -> Files {
        let mut product = files.clone();
        for index in 0..self.tests.len() {
            product.remove(&kept_test(self.profile, index));
        }
        product
    }

    fn advance(&self, index: usize, at: &Path, files: &Files) -> io::Result<Files> {
        let test = &self.tests[index];
        let mut next = match accepted(at, self.profile, files, test)? {
            Some(next) => next,
            None => {
                self.attempt(index, at, files)?;
                accepted(at, self.profile, files, test)?
                    .ok_or(Error::other("Falta o registo da parte."))?
            }
        };
        self.bounded(at, &next)?;
        next.insert(kept_test(self.profile, index), test.clone());
        Ok(next)
    }

    fn attempt(&self, index: usize, at: &Path, files: &Files) -> io::Result<()> {
        let spent = spent(at, |_| true)?;
        require(
            spent < 2,
            "Esta parte já gastou as duas tentativas. Prepare um plano novo.",
        )?;
        require(
            self.profile.snapshot(self.root)? == self.base,
            "O projeto mudou. Prepare um plano novo.",
        )?;
        let (selected, reading) = self.plan.parts[index].select(self.profile, files)?;
        let run = Run {
            reference: plan::reference(&reading),
            ..self.prepare(
                at,
                files.clone(),
                self.plan.part_goal(index),
                self.tests[index].clone(),
                format!("part={:02}\n", index + 1),
                selected,
            )?
        };
        let mode = Mode {
            protected: false,
            retry: spent == 0,
        };
        run.attempt(None, mode).map_err(|error| {
            Error::other(format!(
                "Parte {:02}. {}",
                index + 1,
                stops::describe(&error)
            ))
        })
    }

    fn prepare<'b>(
        &self,
        root: &'b Path,
        base: Files,
        goal: String,
        test: String,
        note: String,
        selected: Files,
    ) -> io::Result<Run<'b>> {
        Ok(Run {
            root,
            profile: self.profile,
            goal,
            evidence: Some(format!("chain_sha256={}\n{note}", self.digest)),
            test,
            members: scope::team(&self.team)?,
            base,
            selected,
            simulate: self.hooks.simulate,
            check: self.hooks.check,
            refusal: Default::default(),
            previous: None,
            reference: String::new(),
            assembled: None,
        })
    }

    // Stop as soon as the whole change is too large for one review.
    fn bounded(&self, at: &Path, next: &Files) -> io::Result<()> {
        let work = at.join("total");
        if work.exists() {
            fs::remove_dir_all(&work)?;
        }
        fs::create_dir(&work)?;
        let next = self.product(next);
        project::save(&work.join("base"), &self.base)?;
        project::save(&work.join("candidate"), &next)?;
        let size = review::diff(&work, &self.base, &next)?.len();
        fs::remove_dir_all(&work)?;
        require(
            size <= MAX_PATCH,
            "A alteração total passa dos 64 KiB. Separe a tarefa em duas.",
        )
    }

    // One normal run on the project itself shows the whole change to the human reviewer.
    fn finish(&self, files: Files) -> io::Result<()> {
        if accepted(self.root, self.profile, &self.base, &self.whole)?.as_ref() == Some(&files) {
            println!("O conjunto já foi revisto. Consulte change.patch em .factory/.");
            return Ok(());
        }
        let mark = format!("chain_sha256={}", self.digest);
        let spent = spent(self.root, |text| text.lines().any(|line| line == mark))?;
        require(
            spent == 0,
            "A revisão do conjunto já foi gasta. As partes ficam guardadas em .factory/.",
        )?;
        let selected = changed(&self.base, &files);
        let run = Run {
            assembled: Some(files),
            ..self.prepare(
                self.root,
                self.base.clone(),
                self.plan.whole_goal(),
                self.whole.clone(),
                format!("parts={}\n", self.plan.parts.len()),
                selected,
            )?
        };
        run.start(None, false, None)
            .map_err(|error| Error::other(format!("Conjunto. {}", stops::describe(&error))))
    }
}

fn changed(base: &Files, files: &Files) -> Files {
    let differs = files
        .iter()
        .filter(|(path, text)| base.get(*path) != Some(text));
    differs
        .map(|(path, text)| (path.clone(), text.clone()))
        .collect()
}

fn kept_test(profile: Profile, index: usize) -> PathBuf {
    let end = match profile {
        Profile::Rust => "rs",
        Profile::Node => "test.mjs",
    };
    format!("tests/factory_part_{:02}.{end}", index + 1).into()
}

/// The accumulated project before a part. A finished copy is checked and never rewritten.
fn step(dir: &Path, profile: Profile, index: usize, files: &Files) -> io::Result<PathBuf> {
    let path = dir.join(format!("{index:02}"));
    if !path.exists() {
        let partial = dir.join("partial");
        if partial.exists() {
            fs::remove_dir_all(&partial)?;
        }
        project::save(&partial, files)?;
        fs::rename(&partial, &path)?;
    }
    require(
        profile.snapshot(&path)? == *files,
        "A cópia acumulada mudou. Prepare um plano novo.",
    )?;
    Ok(path)
}

fn reports(root: &Path) -> io::Result<Vec<(PathBuf, String)>> {
    if !root.join(".factory").exists() {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for id in board::ids(root)? {
        match read_report(root, &id) {
            Ok((text, _)) => found.push((root.join(".factory").join(id), text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(found)
}

// The report names a worker before calling it, so an interrupted call counts as spent.
fn spent(root: &Path, ours: impl Fn(&str) -> bool) -> io::Result<usize> {
    let called = |text: &str| text.lines().any(|line| line.starts_with("dispatch="));
    let reports = reports(root)?;
    Ok(reports.iter().filter(|(_, s)| ours(s) && called(s)).count())
}

/// Find a finished run that still matches this exact input, test and result.
fn accepted(root: &Path, profile: Profile, base: &Files, test: &str) -> io::Result<Option<Files>> {
    let input = [
        ("base_sha256", project::digest(base)?),
        ("acceptance_sha256", project::sha256(test.as_bytes())?),
    ];
    for (dir, text) in reports(root)? {
        let state = text.lines().last().unwrap_or_default();
        let same = input
            .iter()
            .all(|(key, digest)| field(&text, key).is_ok_and(|value| value == digest));
        if same && state == "state=already_satisfied" {
            return Ok(Some(base.clone()));
        }
        if same && state == "state=review_required" {
            let files = profile.snapshot(&dir.join("candidate"))?;
            require(
                field(&text, "review")? == "approved"
                    && field(&text, "candidate_sha256")? == project::digest(&files)?,
                "O registo de uma parte mudou. Prepare um plano novo.",
            )?;
            return Ok(Some(files));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests;
