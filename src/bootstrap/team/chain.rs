//! Runs the parts of one approved plan in order. The only state is the evidence on disk, so an
//! interrupted chain continues at the first part without an accepted run.
mod divide;
mod plan;
mod record;
mod status;

use super::{
    Check, Config, Files, Member, Mode, Profile, Propose, Run, eligibility,
    evidence::{bounded, open_regular, require},
    project, review, scope, stops,
};
use plan::Plan;
use record::{accepted, spent, step};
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

impl Hooks {
    // A test that already passes, or does not compile, could never show that a part worked.
    fn unmet(&self, profile: Profile, root: &Path, name: &str, test: &str) -> io::Result<()> {
        let passes = (self.probe)(profile, root, test)
            .map_err(|error| Error::other(format!("O teste {name} não é válido. {error}")))?;
        if passes {
            return Err(Error::other(format!(
                "O teste {name} já passa no projeto atual."
            )));
        }
        Ok(())
    }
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

struct Request<'a> {
    root: &'a Path,
    config: Config<'a>,
    plan: &'a Path,
    approval: Option<&'a OsString>,
}

fn approval(rest: &[OsString]) -> Option<Option<&OsString>> {
    match rest {
        [] => Some(None),
        [approve, digest] if approve == "--approve" => Some(Some(digest)),
        _ => None,
    }
}

fn parse(args: &[OsString]) -> Option<Request<'_>> {
    let [project, root, flag, team, key, path, rest @ ..] = args else {
        return None;
    };
    let approval = approval(rest)?;
    let config = Config::parse(flag, team)?;
    (project == "--project" && key == "--plan").then_some(Request {
        root: Path::new(root),
        config,
        plan: Path::new(path),
        approval,
    })
}

const HOOKS: Hooks = Hooks {
    simulate: None,
    check: Profile::check,
    probe,
};

fn approve(request: &Request<'_>) -> io::Result<()> {
    let chain = Chain::read(request.root, &request.config, request.plan, HOOKS)?;
    let Some(digest) = request.approval else {
        return chain.describe();
    };
    require(
        digest == chain.digest.as_str(),
        "O plano, os testes, a equipa ou o projeto mudaram. Reveja o plano outra vez.",
    )?;
    chain.run()
}

pub(in crate::bootstrap) fn start(args: &[OsString]) -> ExitCode {
    if args.get(4).is_some_and(|flag| flag == "--divide") {
        return divide::start(args);
    }
    let result = match args {
        [project, root, flag, digest] if project == "--project" && flag == "--status" => {
            status::show(Path::new(root), digest)
        }
        _ => {
            let Some(request) = parse(args) else {
                return ExitCode::from(2);
            };
            approve(&request)
        }
    };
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

fn independent(team: &str) -> io::Result<()> {
    let members = scope::team(team)?;
    let provider = |role| {
        let found = members.iter().find(|m| m.role.id == role);
        found.map(|m| m.adapter.provider)
    };
    require(
        provider("engineer") != provider("reviewer"),
        "Quem escreve e quem revê têm de ser de fornecedores diferentes.",
    )
}

fn file_error(path: &Path, error: Error) -> Error {
    if error.kind() == io::ErrorKind::NotFound {
        Error::other(format!("O ficheiro {} não existe.", path.display()))
    } else {
        error
    }
}

// The acceptance case of each part, then the one for the whole change.
fn tests(plan: &Plan, folder: &Path) -> io::Result<(Profile, Vec<String>, String)> {
    let profile = Profile::from_test(Path::new(&plan.task.test))
        .ok_or(Error::other("Use testes .rs ou .mjs."))?;
    let load = |name: &String| {
        require(
            Profile::from_test(Path::new(name)) == Some(profile),
            "Use a mesma linguagem em todos os testes.",
        )?;
        let path = folder.join(name);
        project::regular(&path).map_err(|error| file_error(&path, error))
    };
    let parts = plan.parts.iter().map(|part| load(&part.test));
    let parts = parts.collect::<io::Result<_>>()?;
    Ok((profile, parts, load(&plan.task.test)?))
}

fn project_files(root: &Path, profile: Profile, plan: &Plan) -> io::Result<Files> {
    let base = profile.snapshot(root)?;
    plan.validate(profile, &base)?;
    require(
        (0..plan::MAX_PARTS).all(|i| !base.contains_key(&kept_test(profile, i))),
        "O projeto já usa o nome reservado tests/factory_part_.",
    )?;
    Ok(base)
}

fn within(size: usize) -> io::Result<()> {
    require(
        size <= MAX_PATCH,
        "A alteração total passa dos 64 KiB. Separe a tarefa em duas.",
    )
}

impl<'a> Chain<'a> {
    fn read(root: &'a Path, config: &Config<'_>, path: &Path, hooks: Hooks) -> io::Result<Self> {
        let file = open_regular(path, File::options().read(true))
            .map_err(|error| file_error(path, error))?;
        let text = bounded(&file, MAX_PLAN)?;
        let plan = Plan::parse(&text)?;
        let folder = path.parent().unwrap_or(Path::new(""));
        let (profile, tests, whole) = tests(&plan, folder)?;
        let team = config.text()?;
        independent(&team)?;
        let mut chain = Self {
            root,
            profile,
            base: project_files(root, profile, &plan)?,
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
                "part={} edit={} create={} read={}",
                plan::number(index),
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

    // Only one process may work on a plan. The lock lasts as long as the returned file.
    fn open(&self) -> io::Result<(PathBuf, File)> {
        let dir = self.dir()?;
        if !dir.exists() {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new().mode(0o700).create(&dir)?;
        }
        let lock = File::create(dir.join("lock"))?;
        lock.try_lock()
            .map_err(|_| Error::other("Este plano já está a correr."))?;
        Ok((dir, lock))
    }

    fn run(&self) -> io::Result<()> {
        let (dir, _lock) = self.open()?;
        if !dir.join("00").exists() {
            self.preflight()?;
        }
        let mut files = self.base.clone();
        for index in 0..self.plan.parts.len() {
            let at = step(&dir, self.profile, index, &files)?;
            files = self.advance(index, &at, &files)?;
            println!("Parte {} concluída.", plan::number(index));
        }
        let last = self.plan.parts.len();
        step(&dir, self.profile, last, &files)?;
        self.finish(self.product(&files))
    }

    fn preflight(&self) -> io::Result<()> {
        let names = self.plan.parts.iter().map(|part| &part.test);
        let whole = (&self.plan.task.test, &self.whole);
        for (name, test) in names.zip(&self.tests).chain([whole]) {
            self.hooks.unmet(self.profile, self.root, name, test)?;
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
                format!("part={}\n", plan::number(index)),
                selected,
            )?
        };
        let mode = Mode {
            protected: false,
            retry: spent == 0,
        };
        run.attempt(None, mode).map_err(|error| {
            Error::other(format!(
                "Parte {}. {}",
                plan::number(index),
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
        within(size)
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
                self.plan.task.goal(),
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
    format!("tests/factory_part_{}.{end}", plan::number(index)).into()
}

#[cfg(test)]
mod tests;
