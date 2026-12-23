mod verify;

use super::super::{
    Mode, Run,
    evidence::{field, profile, read_local, require, run_dir},
    stages::reader,
    stops,
};
use super::{Config, Files, Inputs, Member, Profile, github, member, project, propose, scope};
use std::{
    ffi::OsString,
    io::{self, Error},
    path::{Path, PathBuf},
    process::ExitCode,
};

pub enum Step {
    Generate,
    Run(Mode),
}

pub fn start(args: &[OsString], step: Step) -> ExitCode {
    if let (Step::Generate, [mode, rest @ ..]) = (&step, args)
        && mode == "verify"
    {
        return verify::start(rest);
    }
    let Some((root, team, id, hash)) = options(args) else {
        return ExitCode::from(2);
    };
    match resume(root, team, id, hash, step) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Plano interrompido. {}", stops::describe(&err));
            ExitCode::FAILURE
        }
    }
}

pub(in crate::bootstrap::team) fn options(
    args: &[OsString],
) -> Option<(&Path, Config<'_>, &str, &str)> {
    let [project, root, flag, config, plan, id, approve, hash] = args else {
        return None;
    };
    if [project, plan, approve].map(|s| s.to_str().unwrap_or_default())
        != ["--project", "--plan", "--approve"]
    {
        return None;
    }
    Some((
        Path::new(root),
        Config::parse(flag, config)?,
        id.to_str()?,
        hash.to_str()?,
    ))
}

pub(in crate::bootstrap::team) struct Plan {
    pub(in crate::bootstrap::team) inputs: Inputs,
    goal: String,
    pub(in crate::bootstrap::team) selected: Files,
    pub(in crate::bootstrap::team) digest: String,
}

pub(in crate::bootstrap::team) struct Record {
    text: String,
    digest: String,
    pub(in crate::bootstrap::team) profile: Profile,
    pub(in crate::bootstrap::team) path: PathBuf,
}

impl Record {
    pub(in crate::bootstrap::team) fn open(root: &Path, id: &str) -> io::Result<Self> {
        let dir = run_dir(root, id)?;
        let (text, _) = read_local(root, id, "plan.txt")?;
        let digest = project::sha256(text.as_bytes())?;
        let profile = profile(&text)?;
        let path = dir.join(match profile {
            Profile::Rust => "acceptance.rs",
            Profile::Node => "acceptance.test.mjs",
        });
        Ok(Self {
            text,
            digest,
            profile,
            path,
        })
    }

    fn validate(&self, root: &Path) -> io::Result<Plan> {
        self.bind(Inputs::read(root, self.profile, self.number()?)?)
    }

    pub(in crate::bootstrap::team) fn is_local(&self) -> bool {
        self.text.starts_with("local_task=")
    }

    pub(in crate::bootstrap::team) fn local(&self, root: &Path, id: &str) -> io::Result<Plan> {
        let task = field(&self.text, "local_task")?
            .strip_prefix("local:")
            .ok_or_else(|| stops::INVALID.error())?;
        // The reviewed attempt ID binds the plan to this directory. The trace proves both roles ran.
        let (text, _) = read_local(root, id, "stages-v1.tsv")?;
        let stages = reader::parse(&text, "plan", id)?;
        require(
            stages
                .rows
                .iter()
                .map(|row| (row.role, row.outcome))
                .eq([("product", "ok"), ("architect", "ok")]),
            "Planeamento incompleto",
        )?;
        self.bind(Inputs::local(root, self.profile, task)?)
    }

    fn generation(&self, root: &Path, id: &str) -> io::Result<Plan> {
        if self.is_local() {
            self.local(root, id).map_err(stops::invalid)
        } else {
            self.validate(root)
        }
    }

    pub(in crate::bootstrap::team) fn number(&self) -> io::Result<i32> {
        // Only legacy GitHub plans can reach the remote issue reader.
        const KEYS: &[&str] = &[
            "profile",
            "issue",
            "repository",
            "branch",
            "revision",
            "goal_sha256",
            "base_sha256",
            "criterion",
            "file",
        ];
        if !self.text.lines().all(|line| {
            line.split_once('=')
                .is_some_and(|(key, _)| KEYS.contains(&key))
        }) {
            return Err(stops::INVALID.error());
        }
        field(&self.text, "issue")
            .ok()
            .and_then(github::number)
            .ok_or_else(|| stops::INVALID.error())
    }

    pub(in crate::bootstrap::team) fn bind(&self, inputs: Inputs) -> io::Result<Plan> {
        let dir = self.path.parent().ok_or_else(|| stops::INVALID.error())?;
        let body = self
            .text
            .strip_prefix(&inputs.plan_header(dir)?)
            .ok_or(Error::other("A issue ou a base do plano mudou"))?;
        Plan::parse(inputs, body, self.digest.clone())
    }

    pub(in crate::bootstrap::team) fn approve(&self, approval: &str) -> io::Result<()> {
        (approval == self.digest)
            .then_some(())
            .ok_or_else(|| stops::APPROVAL.error())
    }

    pub(in crate::bootstrap::team) fn test(&self, approval: &str) -> io::Result<String> {
        reviewed(&self.path, &self.digest, approval)
    }

    fn reviewed_run<'a>(
        &self,
        root: &'a Path,
        members: Vec<Member>,
        approval: &str,
    ) -> io::Result<Run<'a>> {
        let test = self.test(approval)?;
        self.validate(root)?
            .execution(root, members, test, approval, None)
    }
}

fn resume(root: &Path, team: Config<'_>, id: &str, approval: &str, step: Step) -> io::Result<()> {
    let record = Record::open(root, id)?;
    let members = team.members()?;
    match step {
        Step::Generate => {
            record.approve(approval)?;
            let qa = member(&members, "qa")?;
            record
                .generation(root, id)?
                .generate(root, &record.path, qa, None)
        }
        Step::Run(mode) => record
            .reviewed_run(root, members, approval)?
            .attempt(Some(id), mode),
    }
}

impl Plan {
    fn parse(inputs: Inputs, body: &str, digest: String) -> io::Result<Self> {
        let mut lines = body.lines();
        let criterion = lines
            .next()
            .and_then(|s| s.strip_prefix("criterion="))
            .and_then(super::dispatch::plain_note)
            .ok_or(Error::other("Critério inválido"))?;
        let names = lines
            .map(|s| s.strip_prefix("file="))
            .collect::<Option<Vec<_>>>()
            .ok_or(Error::other("Âmbito inválido"))?;
        require(!names.is_empty(), "Âmbito vazio")?;
        let selected = scope::select(&inputs.base, &names)?;
        let goal = format!("{}\nAcceptance criterion: {criterion}", inputs.goal());
        Ok(Self {
            inputs,
            goal,
            selected,
            digest,
        })
    }

    pub(in crate::bootstrap::team) fn vacant(path: &Path) -> io::Result<()> {
        let review = path.with_file_name("review.txt");
        for file in [path, &review] {
            require(
                file.symlink_metadata()
                    .is_err_and(|e| e.kind() == io::ErrorKind::NotFound),
                "Já existe um teste ou revisão",
            )?;
        }
        Ok(())
    }

    pub(in super::super) fn generate(
        &self,
        root: &Path,
        path: &Path,
        qa: &Member,
        selection: Option<super::super::selection::Approval>,
    ) -> io::Result<()> {
        Self::vacant(path)?;
        self.check_plan(path)?;
        let mut trace =
            super::super::Trace::qa(root, path, &self.inputs.header()?)?.selected(selection)?;
        let digest = trace.worker(qa, |call| self.draft(root, path, call))?;
        trace.output(&digest);
        Ok(())
    }

    fn draft(&self, root: &Path, path: &Path, qa: super::super::Call<'_>) -> io::Result<String> {
        let answer = propose(
            qa,
            &self.goal,
            &instructions(self.inputs.profile),
            &scope::context(&self.selected),
        )?;
        let test = case(&answer).map_err(|_| stops::refusal(&answer, "qa"))?;
        self.inputs.verify(root)?;
        self.save(path, test)
    }

    fn check_plan(&self, path: &Path) -> io::Result<()> {
        let plan = project::regular(&path.with_file_name("plan.txt"))?;
        require(
            project::sha256(plan.as_bytes())? == self.digest,
            "O plano mudou",
        )
    }

    fn save(&self, path: &Path, test: &str) -> io::Result<String> {
        self.check_plan(path)?;
        let evidence = manifest(&self.digest, test)?;
        super::save_private(path, test)?;
        super::save_private(&path.with_file_name("review.txt"), &evidence)?;
        let digest = project::sha256(evidence.as_bytes())?;
        println!(
            "Reveja o teste antes de o executar: {}\nreview_sha256={digest}",
            path.display()
        );
        Ok(digest)
    }

    fn evidence(&self, approval: &str, plan_id: Option<&str>) -> io::Result<String> {
        let header = match &self.inputs.task {
            super::Task::Issue(issue) => issue.evidence()?,
            super::Task::Local { proof, .. } => {
                let id = plan_id.ok_or_else(|| stops::APPROVAL.error())?;
                format!("{}plan_id={id}\n", super::local_task::run_header(proof)?)
            }
        };
        Ok(format!(
            "{header}plan_sha256={}\nreview_sha256={approval}\n",
            self.digest
        ))
    }

    pub(in crate::bootstrap::team) fn execution<'a>(
        self,
        root: &'a Path,
        members: Vec<Member>,
        test: String,
        approval: &str,
        plan_id: Option<&str>,
    ) -> io::Result<Run<'a>> {
        let evidence = self.evidence(approval, plan_id)?;
        Ok(Run {
            root,
            profile: self.inputs.profile,
            goal: self.goal,
            evidence: Some(evidence),
            test,
            members,
            base: self.inputs.base,
            selected: self.selected,
            simulate: None,
            check: Profile::check,
            refusal: Default::default(),
            previous: None,
            reference: String::new(),
            assembled: None,
        })
    }
}

// Check the original approved files again before resuming the selected run.
pub(in crate::bootstrap::team) fn recheck(root: &Path, id: &str, text: &str) -> io::Result<()> {
    let record = Record::open(root, id)?;
    let plan = record.local(root, id)?;
    let approval = field(text, "review_sha256")?;
    record.test(approval)?;
    require(
        plan.evidence(approval, Some(id))? == text,
        "Plano local desatualizado",
    )
}

pub(in super::super) fn instructions(profile: Profile) -> String {
    let format = match profile {
        Profile::Rust => {
            "Rust integration test in tests/factory_acceptance.rs. For a CLI use env!(\"CARGO_BIN_EXE_<binary>\") with the actual binary name."
        }
        Profile::Node => {
            "JavaScript node:test case in tests/factory_acceptance.test.mjs with relative imports from ../src/."
        }
    };
    format!(
        "Return exactly ACCEPTANCE on line one then the complete source for one {format} Use only the standard library. The test must compile on the original project and fail an assertion on missing behavior. No network, source edits, tools, fences or explanations. If blocked return REQUEST_CHANGES."
    )
}

pub(in super::super) fn case(answer: &str) -> io::Result<&str> {
    let source = answer
        .strip_prefix("ACCEPTANCE\n")
        .ok_or(Error::other("Teste recusado"))?;
    validate_source(source)
}

pub(in super::super) fn validate_source(source: &str) -> io::Result<&str> {
    require(
        !source.trim().is_empty()
            && source.len() <= 32768
            && !source.contains("```")
            && !source
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\t')),
        "Teste inválido",
    )?;
    Ok(source)
}

fn manifest(digest: &str, test: &str) -> io::Result<String> {
    Ok(format!(
        "plan_sha256={digest}\nacceptance_sha256={}\n",
        project::sha256(test.as_bytes())?
    ))
}

fn reviewed(path: &Path, digest: &str, approval: &str) -> io::Result<String> {
    let evidence = project::regular(&path.with_file_name("review.txt"))?;
    if project::sha256(evidence.as_bytes())? != approval {
        return Err(stops::APPROVAL.error());
    }
    let test = project::regular(path)?;
    if evidence != manifest(digest, &test)? {
        return Err(stops::APPROVAL.error());
    }
    Ok(test)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bootstrap::{ResultSet, process::Temp};
    use std::fs;

    #[test]
    fn only_a_bounded_plain_source_response_is_staged() {
        for bad in [
            "",
            "ACCEPTANCE",
            "REQUEST_CHANGES",
            "ACCEPTANCE\n ",
            "ACCEPTANCE\n```rust\na\n```",
            "ACCEPTANCE\nfoo\x1b",
        ] {
            assert!(case(bad).is_err());
        }
        let limit = format!("a\n\t{}", "b".repeat(32765));
        assert_eq!(case(&format!("ACCEPTANCE\n{limit}")).unwrap(), limit);
        assert!(case(&format!("ACCEPTANCE\n{limit}!")).is_err());
    }

    pub(super) fn inputs(goal: &str) -> Inputs {
        Inputs {
            profile: Profile::Node,
            base: Files::from([
                ("package.json".into(), "{}".into()),
                ("src/a.mjs".into(), "old\n".into()),
                ("tests/private.mjs".into(), "PRIVATE".into()),
            ]),
            task: super::super::Task::Issue(github::Issue {
                number: 42,
                repo: "team/tool".into(),
                branch: "main".into(),
                revision: "abc".into(),
                goal: goal.into(),
            }),
        }
    }

    #[test]
    fn a_local_plan_cannot_supply_github_execution_evidence() {
        let mut data = inputs("Count names");
        data.task = super::super::Task::Local {
            id: "42".into(),
            goal: "Count names".into(),
            proof: "local_task=local:42\n".into(),
        };
        let plan = Plan::parse(data, "criterion=Count\nfile=src/a.mjs\n", String::new()).unwrap();
        assert!(
            plan.execution(Path::new("."), vec![], String::new(), "", None)
                .is_err()
        );
    }

    #[test]
    fn incomplete_or_unauthorized_plans_cannot_be_resumed() {
        for body in [
            "",
            "criterion=more\n",
            "criterion=more\nother=a",
            "criterion=more\nfile=tests/private.mjs",
            "criterion=more\nfile=src/a.mjs\nfile=src/a.mjs",
        ] {
            assert!(Plan::parse(inputs("Count names"), body, String::new()).is_err());
        }
    }

    #[test]
    fn reviewed_bytes_stay_local_while_the_proposal_retains_issue_evidence() {
        let tmp = Temp::new().unwrap();
        let root = tmp.path.join("project");
        let inputs = inputs("Count names");
        project::save(&root, &inputs.base).unwrap();
        let body = "criterion=three names\nfile=src/a.mjs\n";
        let text = format!("{}{body}", inputs.header().unwrap());
        let hash = project::sha256(text.as_bytes()).unwrap();
        let plan = Plan::parse(inputs, body, hash.clone()).unwrap();
        let path = tmp.path.join("acceptance.test.mjs");
        let stored = tmp.path.join("plan.txt");
        fs::write(&stored, "edited").unwrap();
        assert!(plan.save(&path, "PRIVATE test").is_err());
        assert!(!path.exists());
        fs::write(&stored, text).unwrap();
        plan.save(&path, "PRIVATE test").unwrap();
        let approval = project::sha256(&fs::read(tmp.path.join("review.txt")).unwrap()).unwrap();
        assert!(reviewed(&path, "wrong plan", &approval).is_err());
        let test = reviewed(&path, &hash, &approval).unwrap();
        let members = scope::team("engineer e codex\nreviewer r claude").unwrap();
        let mut run = plan
            .execution(&root, members, test, &approval, None)
            .unwrap();
        fs::write(&path, "later change").unwrap();
        run.check = |profile, dir, test| {
            assert_eq!(test, "PRIVATE test");
            assert_eq!(profile, Profile::Node);
            Ok(ResultSet {
                passed: 3,
                satisfied: fs::read_to_string(dir.join("src/a.mjs"))? == "new\n",
            })
        };
        run.simulate = Some(|adapter, prompt| {
            assert!(!prompt.contains("PRIVATE"));
            assert!(prompt.contains("Count names\nAcceptance criterion: three names"));
            Ok(if adapter.id == "codex" {
                "EDIT src/a.mjs\nold\nWITH\nnew\nEND EDIT"
            } else {
                "APPROVE"
            }
            .into())
        });
        for _ in 0..2 {
            run.start(Some("factory.0123456789"), false, None).unwrap();
        }
        let dirs: Vec<_> = fs::read_dir(root.join(".factory"))
            .unwrap()
            .map(|d| d.unwrap().path())
            .filter(|path| !path.ends_with("history-sequence-v1"))
            .collect();
        assert_eq!(dirs.len(), 2);
        for attempt in &dirs {
            let metadata = project::regular(&attempt.join("stages-v1.tsv")).unwrap();
            let id = attempt.file_name().unwrap().to_str().unwrap();
            assert!(metadata.starts_with(&format!("v1\trun\t{id}\tfactory.0123456789\n")));
            let usage = project::regular(&attempt.join(format!("usage-{id}.tsv"))).unwrap();
            assert_eq!(usage.lines().next(), metadata.lines().next());
            assert_eq!(usage.lines().skip(1).count(), 2);
        }
        let dir = &dirs[0];
        let report = project::regular(&dir.join("report.txt")).unwrap();
        for (key, value) in [
            ("plan_sha256", hash.as_str()),
            ("review_sha256", &approval),
            ("issue", "42"),
            ("file", "src/a.mjs"),
            ("state", "review_required"),
            ("review", "approved"),
        ] {
            assert_eq!(field(&report, key).unwrap(), value);
        }
        assert_eq!(
            field(&report, "acceptance_sha256").unwrap(),
            project::sha256(b"PRIVATE test").unwrap()
        );
        assert_eq!(fs::read_to_string(root.join("src/a.mjs")).unwrap(), "old\n");
    }
}
