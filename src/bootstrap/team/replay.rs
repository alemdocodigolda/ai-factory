pub(super) mod attempt;
pub(in crate::bootstrap) mod compare;
mod fixtures;
pub(in crate::bootstrap) mod guidance;
mod outcome;
pub(in super::super) mod process;
pub(super) mod qualify;
mod suite;
pub(in crate::bootstrap) mod trial;
pub(in super::super) use outcome::evaluate_attempt;

use super::{
    Adapter, Config, Files, Profile, Run, Trace, dispatch, evidence::require, plan, project, roles,
    scope,
};
use crate::bootstrap::{
    catalogue::{
        self,
        answers::KEY,
        inputs::{CASES, Input},
    },
    process::Temp,
};
use fixtures::Task;
use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, Error, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::ExitCode,
};

// Recompute only after reviewing the bundled simulators, source variants and manifests.
const REVIEWED: &str = "fe6e831bcf1823bc57107163393409097260a6628555d7cd535ce6d5c3b5affc";

fn configuration() -> io::Result<String> {
    let source = [
        include_str!("replay/fixtures.rs"),
        include_str!("../../../tests/catalogue/inputs.rs"),
        include_str!("../../../tests/catalogue/variants.rs"),
        include_str!("../../../Cargo.toml"),
        include_str!("../../../Cargo.lock"),
    ]
    .join("\0");
    project::sha256(source.as_bytes())
}

fn verify(case: Input<'_>, configuration: &str) -> io::Result<String> {
    require(configuration == REVIEWED, "Simuladores sem revisão")?;
    let key = KEY
        .iter()
        .find(|k| k.id == case.id)
        .ok_or(Error::other("Caso sem revisão"))?;
    let hash = project::sha256(catalogue::canonical_input(case).as_bytes())?;
    catalogue::verify(case, *key, &hash).map_err(Error::other)?;
    Ok(hash)
}

fn output_root() -> io::Result<PathBuf> {
    require(
        project::regular(Path::new("Cargo.toml"))? == include_str!("../../../Cargo.toml"),
        "Use a raiz da Factory",
    )?;
    let target = Path::new("target");
    require(
        target.symlink_metadata()?.is_dir(),
        "Diretório de compilação inválido",
    )?;
    let root = target.join("replays");
    let mut builder = fs::DirBuilder::new();
    builder.mode(0o700);
    if let Err(e) = builder.create(&root)
        && e.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(e);
    }
    require(
        root.symlink_metadata()?.is_dir(),
        "Diretório de avaliação inválido",
    )?;
    Ok(root)
}

fn output(id: &str) -> io::Result<PathBuf> {
    let dir = output_root()?.join(id);
    fs::DirBuilder::new().mode(0o700).create(&dir)?;
    Ok(dir)
}

fn build<'a>(case: Input<'_>, root: &'a Path, test: &str) -> io::Result<Run<'a>> {
    let run = definition(case, root, test)?;
    project::save(root, &run.base)?;
    Ok(run)
}

fn definition<'a>(case: Input<'_>, root: &'a Path, test: &str) -> io::Result<Run<'a>> {
    let profile = match case.profile {
        "Rust" => Profile::Rust,
        "Node" => Profile::Node,
        _ => return Err(Error::other("Perfil desconhecido")),
    };
    let base = fixtures::baseline(case, profile);
    let selected = scope::select(&base, &[case.scope])?;
    let preset = if case.role == "qa" { "full" } else { "default" };
    let members = Config::Preset(roles::template(preset).unwrap()).members()?;
    Ok(Run {
        root,
        profile,
        base,
        selected,
        members,
        goal: case.goal.into(),
        evidence: None,
        test: test.into(),
        simulate: Some(fixtures::team_reply),
        check: checked,
        refusal: Default::default(),
        previous: None,
        reference: String::new(),
        assembled: None,
    })
}

// Only the pinned tests can select an assertion. Other failure locations are not evidence.
fn assertion(test: &str) -> Option<(&'static str, usize)> {
    [
        ("agents-count", "base", 5),
        ("count-names", "base", 5),
        ("qa-deadline", "candidate", 2),
        ("qa-order", "candidate", 4),
    ]
    .into_iter()
    .find_map(|(id, stage, line)| {
        let (_, reviewed) = fixtures::simulator(id)?;
        (reviewed == test).then_some((stage, line))
    })
}

fn checked(profile: Profile, source: &Path, test: &str) -> io::Result<super::ResultSet> {
    profile.check_at(source, test, assertion_line(source, test))
}

fn assertion_line(source: &Path, test: &str) -> Option<usize> {
    let (stage, line) = assertion(test)?;
    (source.file_name()? == stage).then_some(line)
}

fn reviewed_test<'a>(response: &'a str, expected: &str) -> io::Result<&'a str> {
    let test = plan::qa::case(response)?;
    require(test == expected, "Teste sem revisão")?;
    Ok(test)
}

fn defect(run: &Run<'_>, fault: &str) -> Files {
    let mut faulty = run.base.clone();
    let name = run.selected.keys().next().unwrap();
    faulty.insert(name.clone(), fault.into());
    faulty
}

fn reference(
    run: &Run<'_>,
    dir: &Path,
    report: &mut File,
    trace: &mut Trace,
    fault: &str,
) -> io::Result<()> {
    let faulty = defect(run, fault);
    writeln!(report, "faulty_sha256={}", project::digest(&faulty)?)?;
    for (stage, files) in [("base", &run.base), ("candidate", &faulty)] {
        trace.checks(stage, || run.assess(dir, stage, files, report))?;
    }
    Ok(())
}

fn worker_input(run: &Run<'_>, member: &super::Member) -> String {
    if member.role.id == "engineer" {
        return member.dispatch_prompt(&run.goal, &scope::context(&run.selected));
    }
    let instruction = if member.role.id == "qa" {
        "Return ACCEPTANCE and one test."
    } else {
        "Review this proposed file."
    };
    member.prompt(&run.goal, instruction, &scope::context(&run.selected))
}

fn record_reply(
    run: &Run<'_>,
    member: &super::Member,
    review: Option<&str>,
    dir: &Path,
    report: &mut File,
) -> io::Result<()> {
    writeln!(report, "dispatch={}", member.role.id)?;
    match review {
        Some(answer @ ("APPROVE" | "REQUEST_CHANGES")) => {
            dispatch::record(member, answer, dir, report)?;
        }
        None => {
            let response = format!("ACCEPTANCE\n{}", run.test);
            reviewed_test(&response, &run.test)?;
        }
        _ => return Err(Error::other("Simulador em falta")),
    }
    Ok(())
}

fn specialist(
    run: &Run<'_>,
    dir: &Path,
    report: &mut File,
    trace: &mut Trace,
    review: Option<&str>,
) -> io::Result<()> {
    let role = if review.is_some() { "reviewer" } else { "qa" };
    let member = run
        .members
        .iter()
        .find(|m| m.role.id == role)
        .ok_or(Error::other("Simulador em falta"))?;
    if let Some(permit) = &member.permit {
        let input = trial::input(run, member, permit.guided);
        return trace.worker(member, |call| permit.specialist(call, &input, dir, report));
    }
    let input = worker_input(run, member);
    writeln!(
        report,
        "input_sha256={}",
        project::sha256(input.as_bytes())?
    )?;
    trace.worker(member, |_| record_reply(run, member, review, dir, report))
}

fn qa(
    run: &Run<'_>,
    dir: &Path,
    report: &mut File,
    trace: &mut Trace,
    fault: &str,
) -> io::Result<()> {
    specialist(run, dir, report, trace, None)?;
    reference(run, dir, report, trace, fault)
}

fn team(
    run: &Run<'_>,
    dir: &Path,
    report: &mut File,
    trace: &mut Trace,
    protected: bool,
) -> io::Result<()> {
    if let Some((files, patch)) = run.evaluate(dir, report, trace, protected)? {
        writeln!(
            report,
            "scope_verified={}",
            run.selected.keys().next().unwrap().display()
        )?;
        writeln!(report, "candidate_sha256={}", project::digest(&files)?)?;
        writeln!(
            report,
            "patch_sha256={}",
            project::sha256(patch.as_bytes())?
        )?;
        writeln!(report, "result=review_required")
    } else {
        writeln!(report, "result=already_satisfied")
    }
}

fn evaluate(
    run: &Run<'_>,
    dir: &Path,
    report: &mut File,
    trace: &mut Trace,
    task: &Task,
) -> io::Result<()> {
    let protected = matches!(task, Task::Protected);
    if !run.check_security(protected, report)? {
        return writeln!(report, "result=missing_security_worker");
    }
    match task {
        Task::Protected => Err(Error::other("Controlo de segurança inesperado")),
        Task::Review(answer) => specialist(run, dir, report, trace, Some(answer)),
        Task::Qa(_) if supervised_qa(run) => specialist(run, dir, report, trace, None),
        Task::Qa(fault) => qa(run, dir, report, trace, fault),
        Task::Engineer | Task::Satisfied => team(run, dir, report, trace, protected),
    }
}

fn supervised_qa(run: &Run<'_>) -> bool {
    run.members
        .iter()
        .any(|m| m.role.id == "qa" && m.permit.is_some())
}

fn available(profile: Profile) -> bool {
    let runtime = match profile {
        Profile::Node => crate::doctor::checks::executable("node").is_some(),
        Profile::Rust => Path::new("/opt/homebrew/bin/cargo").is_file(),
    };
    runtime && Path::new("/usr/bin/sandbox-exec").is_file()
}

fn record_assertion(run: &Run<'_>, report: &mut File) -> io::Result<()> {
    let (stage, line) = assertion(&run.test).ok_or(Error::other("Asserção sem revisão"))?;
    writeln!(report, "assertion={stage}:{line}")
}

fn observe(run: &Run<'_>, attempt: &Path, task: &Task, report: &mut File) -> io::Result<()> {
    let qa_trial = matches!(task, Task::Qa(_)) && supervised_qa(run);
    let ready =
        matches!(task, Task::Review(_) | Task::Protected) || qa_trial || available(run.profile);
    let completed = observe_checks(run, attempt, report, ready, |dir, report, trace| {
        if !qa_trial && matches!(task, Task::Engineer | Task::Qa(_)) {
            record_assertion(run, report)?;
        }
        // A retained QA source belongs to the private attempt, not the disposable checks.
        evaluate(
            run,
            if qa_trial { attempt } else { dir },
            report,
            trace,
            task,
        )
    })?;
    require(completed, "Repetição incompleta")
}

fn observe_checks(
    run: &Run<'_>,
    attempt: &Path,
    report: &mut File,
    ready: bool,
    check: impl FnOnce(&Path, &mut File, &mut Trace) -> io::Result<()>,
) -> io::Result<bool> {
    let mut trace = Trace::replay(attempt)?;
    let dir = run.root.with_file_name("checks");
    fs::create_dir(&dir)?;
    let outcome = require(ready, "Pré-requisito ausente")
        .and_then(|_| check(&dir, report, &mut trace))
        .and_then(|_| run.verify(run.root, &run.base));
    let state = match (&outcome, ready) {
        (Ok(()), _) => "complete",
        (_, false) => "unavailable",
        (Err(e), _) if super::stops::unavailable(e) => "unavailable",
        _ => "failed",
    };
    finish(attempt, report, state)?;
    Ok(outcome.is_ok())
}

fn proof(body: &str, state: &str) -> io::Result<String> {
    project::sha256(format!("{body}state={state}\n").as_bytes())
}

fn finish(attempt: &Path, report: &mut File, state: &str) -> io::Result<()> {
    let stages = fs::read(attempt.join("stages-v1.tsv"))?;
    writeln!(report, "stages_sha256={}", project::sha256(&stages)?)?;
    let body = project::regular(&attempt.join("attempt.txt"))?;
    writeln!(
        report,
        "proof_sha256={}\nstate={state}",
        proof(&body, state)?
    )
}

fn private(path: &Path) -> io::Result<File> {
    File::options()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path)
}

fn begin(dir: &Path, id: &str, case: Input<'_>, digest: &str, config: &str) -> io::Result<File> {
    let mut report = private(&dir.join("attempt.txt"))?;
    writeln!(
        report,
        "format=1\nmode=offline\nattempt={id}\ncase={}\nversion={}\nrole={}\ncase_sha256={digest}\nconfiguration_sha256={config}",
        case.id, case.version, case.role
    )?;
    Ok(report)
}

struct Replay {
    id: String,
    complete: bool,
}

fn replay(case: Input<'_>) -> io::Result<Replay> {
    let config = configuration()?;
    let digest = verify(case, &config)?;
    let (task, test) = fixtures::simulator(case.id).ok_or(Error::other("Simulador em falta"))?;
    let temp = Temp::new()?;
    let id = temp.path.file_name().unwrap().to_str().unwrap();
    let root = temp.path.join("input");
    let run = build(case, &root, test)?;
    let dir = output(id)?;
    println!("{}", dir.display());
    let mut report = begin(&dir, id, case, &digest, &config)?;
    run.describe(&mut report)?;
    // A stopped attempt can still prove that the coordinator handled the stop correctly.
    let complete = observe(&run, &dir, &task, &mut report).is_ok();
    Ok(Replay {
        id: id.to_owned(),
        complete,
    })
}

pub(in super::super) fn start(args: &[OsString]) -> ExitCode {
    if args == ["--all"] {
        return suite::run();
    }
    let [flag, id, version, value] = args else {
        return ExitCode::from(2);
    };
    if flag != "--case" || version != "--version" || value != "1" {
        return ExitCode::from(2);
    }
    let Some(case) = CASES.iter().find(|c| id == c.id && c.version == 1) else {
        return ExitCode::from(2);
    };
    match replay(*case) {
        Ok(record) if record.complete => ExitCode::SUCCESS,
        _ => {
            eprintln!(
                "Repetição incompleta. Confirme a versão, os pré-requisitos e os registos locais."
            );
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_changed_or_unreviewed_content_before_checking() {
        let case = CASES[0];
        let config = configuration().unwrap();
        assert!(verify(case, &config).is_ok());
        assert!(verify(case, "different fixture").is_err());
        assert!(
            verify(
                Input {
                    source: "unreviewed",
                    ..case
                },
                &config
            )
            .is_err()
        );
        assert!(
            verify(
                Input {
                    scope: "src/../escaped.rs",
                    ..case
                },
                &config
            )
            .is_err()
        );
        assert!(fixtures::simulator("unknown").is_none());
        assert!(reviewed_test("ACCEPTANCE\nchanged", "reviewed").is_err());
        assert!(reviewed_test("no", "reviewed").is_err());
        assert_eq!(
            reviewed_test("ACCEPTANCE\nreviewed", "reviewed").unwrap(),
            "reviewed"
        );
    }
    #[test]
    fn only_the_role_input_reaches_the_simulation() {
        for (case, instruction) in [
            (CASES[2], "Return ACCEPTANCE"),
            (CASES[4], "Review this proposed file"),
        ] {
            let temp = Temp::new().unwrap();
            let root = temp.path.join("input");
            let run = build(case, &root, "PRIVATE_TEST").unwrap();
            let worker = run.members.iter().find(|m| m.role.id == case.role).unwrap();
            let input = worker_input(&run, worker);
            assert!(input.contains(instruction) && input.contains(case.goal));
            assert!(input.contains(case.scope) && input.contains(case.source));
            assert!(!input.contains("PRIVATE_TEST"));
            for key in KEY {
                for hidden in [key.steps, key.evidence, key.result, key.sha256] {
                    assert!(!input.contains(hidden));
                }
            }
        }
    }

    #[test]
    fn interruption_leaves_no_completion_marker() {
        let temp = Temp::new().unwrap();
        let id = temp.path.file_name().unwrap().to_str().unwrap();
        let root = temp.path.join("input");
        let case = CASES[0];
        let (task, test) = fixtures::simulator(case.id).unwrap();
        let mut run = build(case, &root, test).unwrap();
        run.check = |_, _, _| panic!("interrupted check");
        let mut report = begin(
            &temp.path,
            id,
            case,
            &verify(case, REVIEWED).unwrap(),
            REVIEWED,
        )
        .unwrap();
        let mut trace = Trace::replay(&temp.path).unwrap();
        let stop = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            evaluate(&run, &temp.path, &mut report, &mut trace, &task)
        }));
        assert!(stop.is_err());
        let stages = fs::read_to_string(temp.path.join("stages-v1.tsv")).unwrap();
        assert!(stages.ends_with("begin\tbase\t-\t-\n"));
        let attempt = fs::read_to_string(temp.path.join("attempt.txt")).unwrap();
        assert!(!attempt.contains("state="));
    }
}
