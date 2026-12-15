use super::super::{
    attempt::{self, Attempt},
    *,
};
use crate::bootstrap::team::{checks::criterion, evidence::field};

pub(super) const TEST: &str = "qa.test";

fn validate_trial(a: &Attempt<'_>) -> io::Result<()> {
    for (name, value) in [
        ("mode", "trial"),
        ("retained_test", TEST),
        ("result", "review_required"),
    ] {
        require(field(&a.report, name)? == value, "Teste não conservado")?;
    }
    require(
        outcome::compare(a, None)? == ("inconclusive", "review_required")
            && process::assess(a) == process::Verdict::Pass("ordered"),
        "Ensaio de QA incompleto",
    )
}

fn retained(id: &str, report: &str) -> io::Result<String> {
    let test = attempt::private(&output_root()?.join(id).join(TEST))?;
    plan::qa::validate_source(&test)?;
    require(
        project::sha256(test.as_bytes())? == field(report, "qa_sha256")?,
        "Teste alterado",
    )?;
    Ok(test)
}

fn check(run: &Run<'_>, files: &Files, assertion: Option<usize>) -> io::Result<bool> {
    let temp = Temp::new()?;
    let source = temp.path.join("input");
    project::save(&source, files)?;
    let result = run.profile.check_at(&source, &run.test, assertion)?;
    require(result.passed == 1, "Controlo inválido")?;
    Ok(result.satisfied)
}

fn verify(id: &str, line: usize, approval: Option<&str>) -> io::Result<()> {
    let a = Attempt::read(id)?;
    let Some((Task::Qa(fault), _)) = fixtures::simulator(a.case.id) else {
        return Err(Error::other("Caso sem referências de QA"));
    };
    validate_trial(&a)?;
    let test = retained(id, &a.report)?;
    require(
        test.lines()
            .nth(line - 1)
            .is_some_and(|s| !s.trim().is_empty()),
        "Linha inválida",
    )?;
    let run = definition(a.case, Path::new(""), &test)?;
    let faulty = defect(&run, fault);
    let details = format!(
        "attempt={id}\ncase={}\ntrial_proof={}\nqa_sha256={}\nbase_sha256={}\nfaulty_sha256={}\nassertion={line}",
        a.case.id,
        field(&a.report, "proof_sha256")?,
        field(&a.report, "qa_sha256")?,
        project::digest(&run.base)?,
        project::digest(&faulty)?
    );
    let digest = project::sha256(details.as_bytes())?;
    let Some(approval) = approval else {
        println!("{details}\napproval_sha256={digest}");
        return Ok(());
    };
    require(approval == digest, "Revisão incompatível")?;
    let correct = matches!(check(&run, &run.base, None), Ok(true));
    let status = criterion(correct.then(|| check(&run, &faulty, Some(line))));
    println!("{details}\nverification={status}");
    require(status == "verified", "Defeito por verificar")
}

pub(super) fn start(args: &[&str]) -> ExitCode {
    let ["--attempt", id, "--assertion", line, rest @ ..] = args else {
        return ExitCode::from(2);
    };
    let Ok(line) = line.parse::<std::num::NonZeroUsize>() else {
        return ExitCode::from(2);
    };
    let approval = match rest {
        [] => None,
        ["--approve", hash] => Some(*hash),
        _ => return ExitCode::from(2),
    };
    match verify(id, line.get(), approval) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => {
            eprintln!(
                "Verificação de QA sem sucesso. Confirme o ensaio, o teste, a linha e a aprovação."
            );
            ExitCode::FAILURE
        }
    }
}
