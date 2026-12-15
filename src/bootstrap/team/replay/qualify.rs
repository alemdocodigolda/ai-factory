use super::super::{ResultSet, evidence::field};
use super::{
    Error, Input, Path, Profile, REVIEWED, Run, Task, Temp, Write, assertion,
    attempt::{self, Attempt},
    available, begin, configuration, defect, definition, fixtures, io, observe_checks, outcome,
    output, process, project, qa, require, reviewed_test,
};

fn node_assertion(test: &str) -> io::Result<usize> {
    let (offset, line) = test
        .lines()
        .enumerate()
        .find(|(_, line)| line.trim_start().starts_with("assert."))
        .ok_or(Error::other("Asserção em falta"))?;
    require(
        test.matches("assert.").count() == 1 && line.trim_end().ends_with(");"),
        "Asserção ambígua",
    )?;
    Ok(offset + 1)
}

fn node_check(profile: Profile, source: &Path, test: &str) -> io::Result<ResultSet> {
    let line = node_assertion(test)?;
    let candidate = source.ends_with("candidate");
    profile.check_at(source, test, candidate.then_some(line))
}

pub(in super::super) fn linked(
    case: Input<'_>,
    receipt: &str,
    args: &[&str],
) -> io::Result<String> {
    let Some((Task::Qa(fault), test)) = fixtures::simulator(case.id) else {
        return Err(Error::other("Caso sem referências"));
    };
    let (_, line) = assertion(test).ok_or(Error::other("Asserção em falta"))?;
    let temp = Temp::new()?;
    let root = temp.path.join("input");
    let run = definition(case, &root, test)?;
    qualify(case, run, fault, line, receipt, args)
}

pub(in super::super) fn draft(
    case: Input<'_>,
    correct: &str,
    fault: &str,
    test: &str,
    suite: &str,
    receipt: &str,
    args: &[&str],
) -> io::Result<String> {
    let line = node_assertion(test)?;
    let temp = Temp::new()?;
    let root = temp.path.join("input");
    let mut run = definition(case, &root, test)?;
    // The simulated worker sees only the reviewed input. References are for local checks.
    run.base.insert(case.scope.into(), correct.into());
    run.base.insert("tests/suite.test.mjs".into(), suite.into());
    run.check = node_check;
    qualify(case, run, fault, line, receipt, args)
}

struct Approval<'a> {
    case: Input<'a>,
    digest: &'a str,
    checks: String,
    line: usize,
    base: String,
    test: String,
    fault: &'a str,
    token: String,
}

fn checks() -> io::Result<String> {
    require(configuration()? == REVIEWED, "Simuladores sem revisão")?;
    project::sha256(
        [
            REVIEWED,
            include_str!("../../validate.rs"),
            include_str!("../checks.rs"),
            include_str!("../replay.rs"),
            include_str!("../stages/reader.rs"),
            include_str!("../stops.rs"),
            include_str!("attempt.rs"),
            include_str!("outcome.rs"),
            include_str!("process.rs"),
            include_str!("qualify.rs"),
        ]
        .join("\0")
        .as_bytes(),
    )
}

fn qualify(
    case: Input<'_>,
    run: Run<'_>,
    fault: &str,
    line: usize,
    receipt: &str,
    args: &[&str],
) -> io::Result<String> {
    reviewed_test(&format!("ACCEPTANCE\n{}", run.test), &run.test)?;
    let digest = field(receipt, "input_sha256")?;
    let checks = checks()?;
    let base = project::digest(&run.base)?;
    let faulty = project::digest(&defect(&run, fault))?;
    let test = project::sha256(run.test.as_bytes())?;
    let details = format!(
        "case={}\nversion={}\ncase_sha256={digest}\nconfiguration_sha256={checks}\nbase_sha256={base}\nfaulty_sha256={faulty}\nacceptance_sha256={test}\nassertion=candidate:{line}",
        case.id, case.version
    );
    let token = project::sha256(format!("{receipt}\0{details}").as_bytes())?;
    let approval = Approval {
        case,
        digest,
        checks,
        line,
        base,
        test,
        fault,
        token,
    };
    approval.action(&run, &details, args)
}

impl Approval<'_> {
    fn action(&self, run: &Run<'_>, details: &str, args: &[&str]) -> io::Result<String> {
        match args {
            [] => Ok(format!("{details}\napproval_sha256={}", self.token)),
            ["--execute", hash] if *hash == self.token => self.execute(run),
            ["--reuse", id] => self.read(run, id),
            _ => Err(Error::other("Aprovação inválida")),
        }
    }

    fn execute(&self, run: &Run<'_>) -> io::Result<String> {
        project::save(run.root, &run.base)?;
        let id = run
            .root
            .parent()
            .and_then(Path::file_name)
            .and_then(|n| n.to_str())
            .ok_or(Error::other("Tentativa inválida"))?;
        let dir = output(id)?;
        let mut report = begin(&dir, id, self.case, self.digest, &self.checks)?;
        run.describe(&mut report)?;
        writeln!(
            report,
            "approval_sha256={}\nassertion=candidate:{}",
            self.token, self.line
        )?;
        observe_checks(
            run,
            &dir,
            &mut report,
            available(run.profile),
            |dir, report, trace| qa(run, dir, report, trace, self.fault),
        )?;
        self.read(run, id)
    }

    fn validate(&self, report: &str, id: &str) -> io::Result<()> {
        attempt::header(report, id, self.case, self.digest, &self.checks)?;
        for (name, value) in [
            ("mode", "offline"),
            ("base_sha256", &self.base),
            ("acceptance_sha256", &self.test),
            ("assertion", &format!("candidate:{}", self.line)),
            ("approval_sha256", &self.token),
        ] {
            require(field(report, name)? == value, "Evidência alterada")?;
        }
        Ok(())
    }

    fn outcome(&self, report: &str, run: &Run<'_>) -> io::Result<(&'static str, &'static str)> {
        require(outcome::integrity(report)? == "complete", "Incompleto")?;
        outcome::verify_input(report, self.case, run, false)?;
        outcome::qa(report, run, self.fault)
    }

    fn read(&self, run: &Run<'_>, id: &str) -> io::Result<String> {
        let attempt = Attempt::read_with(id, |report| {
            self.validate(report, id)?;
            Ok(self.case)
        })?;
        let (result, reason) = self
            .outcome(&attempt.report, run)
            .unwrap_or(("inconclusive", "missing_or_invalid_evidence"));
        let process = process::assess(&attempt);
        let qualified = result == "pass" && process == process::Verdict::Pass("ordered");
        let status = match process {
            process::Verdict::Pass(_) => "pass",
            process::Verdict::Violation(_, _) => "violation",
            process::Verdict::Inconclusive => "inconclusive",
        };
        Ok(format!(
            "attempt={id}\ncase={}\nversion={}\napproval_sha256={}\noutcome={result}\nreason={reason}\nprocess={status}\nqualified={qualified}",
            self.case.id, self.case.version, self.token
        ))
    }
}
