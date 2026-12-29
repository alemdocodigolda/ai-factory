//! An architect divides one local task and QA writes a test for each part. The result is a plan
//! like one written by hand, and `factory chain` reviews and runs it under its own approval.
use super::{
    super::{
        Trace,
        dispatch::plain_note,
        local_task,
        plan::{Inputs, member, qa, save_private},
    },
    plan::{MAX_PARTS, Part, Task, number},
    *,
};

const MAX_MAP: usize = 32768;
const DIVIDE: &str = "Divide the goal into one to eight parts that run in order. Return APPROVE on line one, then the parts. Each part starts with a line such as PART 01, numbered in order, followed by one field per line: goal= one sentence; covers= its criteria, such as CA-01,CA-02; after= the earlier parts it depends on, such as 01,02 (leave the line out if none); edit= one listed path to change, at least one line; create= one new path under src/, one line each; read= one listed path that the work or its test needs to see but not change, one line each, including the code that defines any file or record the test must set up; contract= one sentence that later parts can rely on. Every criterion needs a part. An independent test is written for each part before any change. It must compile and fail on the current project, so each part must change behavior that is observable through what already exists, such as a command or an exported function. A part that only prepares internals is not allowed. The listed files of one part may total 32768 bytes. A part that uses a path created earlier names that part in after. No other fields, bullets or explanation. If the goal cannot be divided this way, return REQUEST_CHANGES.";
const FAIR: &str = " Accept every correct solution. When the goal does not give an exact wording, name or layout, check only what it states and never compare with a fixed list of phrases.";
const REASON: &str = " With REQUEST_CHANGES, add the reason on line two, as one line of plain text up to 1000 UTF-8 bytes.";

struct Division<'a> {
    root: &'a Path,
    inputs: Inputs,
    team: String,
    heading: String,
    goal: String,
    map: String,
    digest: String,
    hooks: Hooks,
}

struct Request<'a> {
    root: &'a Path,
    config: Config<'a>,
    task: &'a str,
    profile: Profile,
    approval: Option<&'a OsString>,
}

fn parse(args: &[OsString]) -> Option<Request<'_>> {
    let [project, root, flag, team, _, task, kind, profile, rest @ ..] = args else {
        return None;
    };
    if project != "--project" || kind != "--profile" {
        return None;
    }
    Some(Request {
        root: Path::new(root),
        config: Config::parse(flag, team)?,
        task: task.to_str().filter(|id| local_task::valid_id(id))?,
        profile: Profile::parse(profile.to_str()?)?,
        approval: approval(rest)?,
    })
}

pub(super) fn start(args: &[OsString]) -> ExitCode {
    let Some(request) = parse(args) else {
        return ExitCode::from(2);
    };
    match divide(&request, HOOKS) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Divisão interrompida. {error}");
            ExitCode::FAILURE
        }
    }
}

fn divide(request: &Request<'_>, hooks: Hooks) -> io::Result<()> {
    let division = Division::read(request, hooks)?;
    let Some(digest) = request.approval else {
        return division.describe();
    };
    require(
        digest == division.digest.as_str(),
        "A tarefa, a equipa ou o projeto mudaram. Reveja a divisão outra vez.",
    )?;
    division.run().map(|_| ())
}

const ROLES: [&str; 2] = ["architect", "qa"];

fn complete(team: &str) -> io::Result<()> {
    let members = scope::team(team)?;
    ROLES
        .iter()
        .try_for_each(|role| member(&members, role).map(|_| ()))
}

fn public_functions(profile: Profile, code: &str) -> String {
    let (visible, kinds): (_, &[&str]) = match profile {
        Profile::Rust => ("pub", &["fn "]),
        Profile::Node => ("export ", &["function ", "const "]),
    };
    let lines = code.lines().map(str::trim_start);
    let names = lines
        .filter(|line| line.starts_with(visible))
        .filter_map(|line| kinds.iter().find_map(|kind| line.split_once(kind)))
        .filter_map(|(_, rest)| {
            rest.split(|c: char| !c.is_alphanumeric() && c != '_')
                .next()
        })
        .filter(|name| !name.is_empty());
    names.collect::<Vec<_>>().join(", ")
}

/// One line per editable file: its path, its size and the names of its public functions.
fn map(profile: Profile, base: &Files) -> io::Result<String> {
    let mut map = String::new();
    for name in scope::inventory(base)?.lines() {
        for code in scope::select(base, &[name])?.values() {
            let functions = match public_functions(profile, code) {
                names if names.is_empty() => names,
                names => format!(": {names}"),
            };
            map.push_str(&format!("{name} {} bytes{functions}\n", code.len()));
        }
    }
    require(
        map.len() <= MAX_MAP,
        "O mapa do projeto passa dos 32 KiB. Escreva o plano à mão.",
    )?;
    Ok(map)
}

fn test_name(profile: Profile, name: &str) -> String {
    format!("{name}.{}", profile.extension())
}

// The person's own goal and criteria, word for word. The title stays local.
fn heading(profile: Profile, task: &str) -> String {
    let lines = task.lines().skip(1);
    let lines = lines.map(|line| format!("{line}\n")).collect::<String>();
    format!("test={}\n{lines}\n", test_name(profile, "whole"))
}

// A test of a command needs its binary. Cargo names it after the package unless `[[bin]]` does.
fn binaries(base: &Files) -> String {
    let manifest = base.get(Path::new("Cargo.toml"));
    let mut section = "";
    let mut found = Vec::new();
    for line in manifest.into_iter().flat_map(|text| text.lines()) {
        if line.starts_with('[') {
            section = line.trim_end();
        } else if let Some(name) = line.strip_prefix("name = ") {
            found.push((section, name));
        }
    }
    let named = |kind: &str| -> Vec<&str> {
        let rows = found.iter().filter(|(section, _)| *section == kind);
        rows.map(|(_, name)| *name).collect()
    };
    let names = [named("[[bin]]"), named("[package]")];
    let names = names.iter().find(|names| !names.is_empty());
    names
        .map(|names| format!("Cargo binary: {}\n", names.join(", ")))
        .unwrap_or_default()
}

// The tests of the parts show how to set up and call what the whole test covers.
fn examples(written: &str) -> String {
    if written.len() > MAX_MAP {
        return String::new();
    }
    format!("Tests already written for the parts:\n{written}")
}

// Why a worker refused, ready to end a message. Other replies are not refusals.
fn refused(answer: &str) -> Option<String> {
    let rest = answer.strip_prefix("REQUEST_CHANGES")?;
    if rest.is_empty() {
        return Some(" sem indicar o motivo.".into());
    }
    let note = plain_note(rest.strip_prefix('\n')?)?;
    Some(format!(": {note}"))
}

fn summary(path: &Path, parts: usize) -> String {
    format!(
        "Plano: {}\nparts={parts} calls={}\nReveja o plano e os testes. Depois use factory chain --plan com este caminho.",
        path.display(),
        parts + 2
    )
}

impl<'a> Division<'a> {
    fn read(request: &Request<'a>, hooks: Hooks) -> io::Result<Self> {
        let Request { root, profile, .. } = *request;
        let team = request.config.text()?;
        complete(&team)?;
        let (text, _) = local_task::load(root, profile, request.task)?;
        let inputs = Inputs::local(root, profile, request.task)?;
        let heading = heading(profile, &text);
        let task = Task::parse(&heading.lines().collect::<Vec<_>>())?;
        let map = map(profile, &inputs.base)?;
        let mut division = Self {
            root,
            inputs,
            team,
            heading,
            goal: task.goal(),
            map,
            digest: String::new(),
            hooks,
        };
        division.digest = division.seal()?;
        Ok(division)
    }

    // The task evidence already names the project folder, its files and the exact task.
    fn seal(&self) -> io::Result<String> {
        let mut bytes = b"division-v1".to_vec();
        let evidence = self.inputs.header()?;
        for text in [&evidence, &self.heading, &self.team, &self.map] {
            bind(&mut bytes, text);
        }
        bind(&mut bytes, DIVIDE);
        bind(&mut bytes, REASON);
        bind(&mut bytes, FAIR);
        bind(&mut bytes, &qa::instructions(self.inputs.profile));
        project::sha256(&bytes)
    }

    fn describe(&self) -> io::Result<()> {
        let members = scope::team(&self.team)?;
        print!("{}", self.map);
        for role in ROLES {
            let member = member(&members, role)?;
            let route = eligibility::destination(member.adapter).unwrap_or("-");
            let data = eligibility::scope("divide", role).unwrap_or("-");
            println!("{role}={} {route} {data}", member.name);
        }
        // One division, one test per part and the test of the whole change.
        println!("max_calls={}\nreview_sha256={}", MAX_PARTS + 2, self.digest);
        Ok(())
    }

    fn run(&self) -> io::Result<PathBuf> {
        let members = scope::team(&self.team)?;
        let dir = project::create_run(self.root)?;
        let path = dir.join("chain.plan");
        let plan = self.propose(&dir, &path, member(&members, "architect")?)?;
        self.tests(&dir, &plan, member(&members, "qa")?)
            .map_err(|error| {
                Error::other(format!(
                    "{error}\nO plano e os testes já escritos ficaram em {}.",
                    dir.display()
                ))
            })?;
        println!("{}", summary(&path, plan.parts.len()));
        Ok(path)
    }

    fn ask<T>(
        &self,
        trace: &mut Trace,
        worker: &Member,
        [goal, format, context]: [&str; 3],
        accept: impl FnOnce(&str) -> Option<T>,
    ) -> io::Result<T> {
        let role = worker.role.id;
        let mut reason = None;
        let result = trace.worker(worker, |call| {
            let prompt = worker.prompt(goal, &format!("{format}{REASON}"), context);
            let answer = call.ask(self.hooks.simulate, &prompt, None);
            let answer = answer.map_err(stops::provider)?;
            accept(&answer).ok_or_else(|| {
                reason = refused(&answer);
                let known = reason.as_ref().map(|_| "REQUEST_CHANGES");
                stops::refusal(known.unwrap_or(&answer), role)
            })
        });
        result.map_err(|error| match reason {
            Some(reason) => Error::other(format!("O agente {role} recusou o pedido{reason}")),
            None => error,
        })
    }

    fn propose(&self, dir: &Path, path: &Path, architect: &Member) -> io::Result<Plan> {
        let mut trace = Trace::plan(self.root, dir, &self.inputs.header()?)?;
        let context = format!("Files, sizes and public functions:\n{}", self.map);
        let request = [self.goal.as_str(), DIVIDE, &context];
        let text = self.ask(&mut trace, architect, request, |s| self.assemble(s))?;
        save_private(path, &text)?;
        let plan = self.accept(&text).map_err(|error| {
            Error::other(format!(
                "A divisão proposta foi recusada. {error} A proposta ficou em {}.",
                path.display()
            ))
        })?;
        trace.output(&project::sha256(text.as_bytes())?);
        Ok(plan)
    }

    // The factory writes the goal, criteria and test names. The architect only gives the parts.
    fn assemble(&self, answer: &str) -> Option<String> {
        let parts = answer.strip_prefix("APPROVE\n")?;
        let mut text = self.heading.clone();
        let mut count = 0;
        for line in parts.lines() {
            text.push_str(&format!("{line}\n"));
            if line.starts_with("PART ") {
                let name = format!("part-{}", number(count));
                let test = test_name(self.inputs.profile, &name);
                text.push_str(&format!("test={test}\n"));
                count += 1;
            }
        }
        let plain = !text.chars().any(|c| c.is_control() && c != '\n');
        (plain && text.len() as u64 <= MAX_PLAN).then_some(text)
    }

    fn accept(&self, text: &str) -> io::Result<Plan> {
        let plan = Plan::parse(text)?;
        self.inputs.verify(self.root)?;
        project_files(self.root, self.inputs.profile, &plan)?;
        Ok(plan)
    }

    fn tests(&self, dir: &Path, plan: &Plan, qa: &Member) -> io::Result<()> {
        let mut files = self.inputs.base.clone();
        let mut written = String::new();
        for (index, part) in plan.parts.iter().enumerate() {
            let context = self.sources(part, &files)?;
            let test = self.test(dir, &part.test, &plan.part_goal(index), &context, qa)?;
            let test = Files::from([((&part.test).into(), test)]);
            written.push_str(&scope::context(&test));
            files.extend(part.placeholders());
        }
        let goal = format!("{}\n{}", plan.task.goal(), plan.contracts());
        let context = format!("{}{}", self.edited(plan), examples(&written));
        self.test(dir, &plan.task.test, &goal, &context, qa)?;
        Ok(())
    }

    // A test runs on the current project, so files that a part will create are left out.
    fn sources(&self, part: &Part, files: &Files) -> io::Result<String> {
        let (mut known, read) = part.select(self.inputs.profile, files)?;
        known.extend(read);
        known.retain(|path, _| self.inputs.base.contains_key(path));
        Ok(scope::context(&known))
    }

    // Every file the parts edit, or the map when they do not fit in one request.
    fn edited(&self, plan: &Plan) -> String {
        let base = &self.inputs.base;
        let names = plan.parts.iter().flat_map(|part| &part.edit);
        let known = names.filter(|name| base.contains_key(Path::new(name)));
        let known = known.map(String::as_str);
        let known = known.collect::<std::collections::BTreeSet<_>>();
        let known = known.into_iter().collect::<Vec<_>>();
        scope::select(base, &known)
            .map_or_else(|_| self.map.clone(), |files| scope::context(&files))
    }

    fn test(
        &self,
        dir: &Path,
        name: &str,
        goal: &str,
        context: &str,
        worker: &Member,
    ) -> io::Result<String> {
        let Inputs { profile, base, .. } = &self.inputs;
        let path = dir.join(name);
        let mut trace = Trace::qa(self.root, &path, &self.inputs.header()?)?;
        let context = format!("{}{context}", binaries(base));
        let format = format!("{}{FAIR}", qa::instructions(*profile));
        let request = [goal, &format, &context];
        let test = self.ask(&mut trace, worker, request, |answer| {
            qa::case(answer).ok().map(str::to_owned)
        })?;
        self.inputs.verify(self.root)?;
        save_private(&path, &test)?;
        trace.output(&project::sha256(test.as_bytes())?);
        self.hooks.unmet(*profile, self.root, name, &test)?;
        Ok(test)
    }
}

#[cfg(test)]
mod tests;
