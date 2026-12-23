use super::*;
use std::path::PathBuf;

const NEW: &str = "CREATE src/new.mjs\nexport const n = 1;\nEND EDIT";

fn creating(base: &Files, names: &[&str]) -> io::Result<Files> {
    let mut selected = scope::select(base, &["src/a.mjs"])?;
    scope::create(base, &mut selected, names)?;
    Ok(selected)
}

fn sources() -> Files {
    Files::from([
        ("src/a.mjs".into(), "old\n".into()),
        ("src/dir/b.mjs".into(), "PRIVATE".into()),
    ])
}

#[test]
fn creates_only_approved_new_source_files() {
    let base = sources();
    let selected = creating(&base, &["src/new.mjs"]).unwrap();
    let context = scope::task_context(&base, &selected);
    assert_eq!(
        context,
        "FILE src/a.mjs\nold\nEND FILE\nNew files you may create: src/new.mjs\n"
    );
    let changed = scope::edits(&base, &selected, &format!("{ANSWER}\n{NEW}")).unwrap();
    assert_eq!(changed[Path::new("src/new.mjs")], "export const n = 1;\n");
    assert_eq!(changed[Path::new("src/a.mjs")], "new\n");
    assert_eq!(changed.len(), 3);
    assert_eq!(scope::edits(&base, &selected, ANSWER).unwrap().len(), 2);
    for (reply, refused) in [
        (NEW.replace("new.mjs", "other.mjs"), true),
        (NEW.replace("src/new.mjs", "tests/new.mjs"), true),
        (NEW.replace("export", "#[cfg(test)]"), true),
        (NEW.replace("export const n = 1;", " "), false),
        (NEW.replace("new.mjs", "a.mjs"), false),
        (format!("{NEW}\n{NEW}"), false),
        (ANSWER.replace("a.mjs", "new.mjs"), false),
        (format!("{ANSWER}\n{}", NEW.replace("new", "a")), false),
    ] {
        let error = scope::edits(&base, &selected, &reply).unwrap_err();
        let code = stops::describe(&error).reason.code();
        assert_eq!(code == "scope_refused", refused, "{reply}");
    }
}

#[test]
fn refuses_new_paths_that_exist_or_collide_with_the_project() {
    let base = sources();
    for name in [
        "src/a.mjs",
        "src/A.mjs",
        "src/dir",
        "src/Dir/new.mjs",
        "src/a.mjs/new.mjs",
        "src/../new.mjs",
        "tests/new.mjs",
        "new.mjs",
    ] {
        assert!(creating(&base, &[name]).is_err(), "{name}");
    }
    assert!(creating(&base, &["src/new.mjs", "src/new.mjs"]).is_err());
    assert!(creating(&base, &["src/dir/new.mjs", "src/more/new.mjs"]).is_ok());
}

type Attempts = Vec<(String, PathBuf)>;

fn request(tmp: &Temp, extra: &[&str]) -> (PathBuf, Vec<OsString>) {
    let root = tmp.path.join("root");
    let mut args = fixture(&root);
    let end = args.len() - 1;
    args.splice(end..end, extra.iter().map(OsString::from));
    (root, args)
}

#[test]
fn a_new_file_needs_its_own_flag_and_the_project_language() {
    let tmp = Temp::new().unwrap();
    let (root, args) = request(&tmp, &["--create", "src/new.mjs"]);
    let parsed = parse(&args).unwrap();
    assert_eq!(
        (parsed.files, parsed.created),
        (vec!["src/a.mjs"], vec!["src/new.mjs"])
    );
    for name in ["src/new.rs", "src/new", "src/b.mjs"] {
        let mut args = args.clone();
        args[9] = name.into();
        assert!(run(parse(&args).unwrap(), Mode::default(), Some(ask), assess).is_err());
    }
    assert!(!root.join(".factory").exists());
    let agent: Propose = |a, p| match a.id {
        "claude" => Ok(format!("{ANSWER}\n{NEW}")),
        _ => {
            assert!(p.contains("--- /dev/null\n+++ b/src/new.mjs"));
            Ok("APPROVE".into())
        }
    };
    run(parse(&args).unwrap(), Mode::default(), Some(agent), assess).unwrap();
    let (_, dir) = attempts(&root).remove(0);
    assert!(dir.join("candidate/src/new.mjs").is_file());
    assert!(!root.join("src/new.mjs").exists());
}

// Every attempt's report and directory, first attempt first.
fn attempts(root: &Path) -> Attempts {
    let mut found = board::ids(root)
        .unwrap()
        .into_iter()
        .map(|id| {
            let dir = root.join(".factory").join(id);
            (project::regular(&dir.join("report.txt")).unwrap(), dir)
        })
        .collect::<Vec<_>>();
    found.sort_by_key(|(report, _)| report.contains("retry_of="));
    found
}

fn retried(agent: Propose, check: Check) -> (io::Result<()>, Attempts, Temp) {
    let tmp = Temp::new().unwrap();
    let (root, args) = request(&tmp, &[]);
    let mode = Mode {
        retry: true,
        ..Mode::default()
    };
    let result = run(parse(&args).unwrap(), mode, Some(agent), check);
    (result, attempts(&root), tmp)
}

fn second(prompt: &str) -> bool {
    prompt.contains("Your previous reply was refused.")
}

const BROKEN: &str = "EDIT src/a.mjs\nold\nWITH\nbroken\nEND EDIT";

fn correcting(a: &Adapter, p: &str) -> io::Result<String> {
    match a.id {
        "codex" => Ok("APPROVE".into()),
        _ if !second(p) => Ok(BROKEN.into()),
        _ => {
            assert!(p.contains("FILE src/a.mjs\nold\nEND FILE"));
            assert!(p.contains("src/a.mjs:1:1: error: broken"));
            assert!(p.contains(BROKEN));
            Ok(ANSWER.into())
        }
    }
}

fn compiles(_: Profile, path: &Path, _: &str) -> io::Result<ResultSet> {
    let source = fs::read_to_string(path.join("src/a.mjs"))?;
    if source == "broken\n" {
        return Err(Failure::error(
            "Compilação isolada falhou",
            "src/a.mjs:1:1: error: broken".into(),
        ));
    }
    Ok(ResultSet {
        passed: 3,
        satisfied: source == "new\n",
    })
}

#[test]
fn one_retry_corrects_a_reply_that_does_not_compile() {
    let (result, found, _tmp) = retried(correcting, compiles);
    result.unwrap();
    let [(first, old), (last, new)] = found.as_slice() else {
        panic!("{}", found.len());
    };
    assert!(first.contains("stop_stage=candidate\nstop_reason=checks_failed\n"));
    assert_eq!(calls(first), ["engineer"]);
    let saved = project::regular(&old.join("failure.txt")).unwrap();
    assert_eq!(saved, "src/a.mjs:1:1: error: broken\n");
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(old.join("failure.txt")).unwrap().permissions();
    assert_eq!(mode.mode() & 0o777, 0o600);
    let id = old.file_name().unwrap().to_str().unwrap();
    assert_eq!(evidence::field(last, "retry_of").unwrap(), id);
    assert_eq!(calls(last), ["engineer", "reviewer"]);
    assert!(last.ends_with("state=review_required\n"));
    assert!(new.join("change.patch").is_file() && !new.join("failure.txt").exists());
    assert!(!old.join("change.patch").exists());
}

#[test]
fn a_second_failure_stops_the_work() {
    let (result, found, _tmp) = retried(|_, _| Ok(BROKEN.into()), compiles);
    assert!(result.is_err());
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|(text, _)| calls(text) == ["engineer"]));
}

#[test]
fn the_error_is_kept_without_a_retry_by_default() {
    let tmp = Temp::new().unwrap();
    let (root, args) = request(&tmp, &[]);
    let result = run(
        parse(&args).unwrap(),
        Mode::default(),
        Some(correcting),
        compiles,
    );
    assert!(result.is_err());
    let found = attempts(&root);
    assert_eq!(found.len(), 1);
    assert!(found[0].1.join("failure.txt").is_file());
}

#[test]
fn the_retry_explains_an_unusable_reply_an_unmet_goal_or_a_refusal() {
    let unusable: Propose = |a, p| match a.id {
        "codex" => Ok("APPROVE".into()),
        _ if !second(p) => Ok(ANSWER.replace("old", "absent")),
        _ => {
            assert!(p.contains("Trecho ausente ou repetido"));
            Ok(ANSWER.into())
        }
    };
    let unmet: Propose = |a, p| match a.id {
        "codex" => Ok("APPROVE".into()),
        _ if !second(p) => Ok(ANSWER.replace("new", "other")),
        _ => {
            assert!(p.contains("the goal is not met yet"));
            assert!(!p.contains("PRIVATE"));
            Ok(ANSWER.into())
        }
    };
    let refused: Propose = |a, p| match a.id {
        "codex" if p.contains("+new\n") => Ok("REQUEST_CHANGES\nName the value.".into()),
        "codex" => Ok("APPROVE".into()),
        _ if !second(p) => Ok(ANSWER.into()),
        _ => {
            assert!(p.contains("The reviewer requested changes: Name the value."));
            Ok(ANSWER.replace("new", "named"))
        }
    };
    let any: Check = |_, path, _| {
        Ok(ResultSet {
            passed: 3,
            satisfied: path.ends_with("candidate"),
        })
    };
    for (agent, check) in [(unusable, assess as Check), (unmet, assess), (refused, any)] {
        let (result, found, _tmp) = retried(agent, check);
        result.unwrap();
        assert_eq!(found.len(), 2);
        assert!(found[0].1.join("failure.txt").is_file());
    }
}

#[test]
fn scope_provider_and_base_failures_are_never_retried() {
    let bad: Check = |_, _, _| Err(Failure::error("Testes isolados falharam", "x".into()));
    let slow: Check = |_, path, _| {
        if path.ends_with("base") {
            return Ok(ResultSet {
                passed: 3,
                satisfied: false,
            });
        }
        Err(Error::new(io::ErrorKind::TimedOut, "Tempo esgotado"))
    };
    let outside: Propose = |_, _| Ok(ANSWER.replace("a.mjs", "b.mjs"));
    let missing: Propose = |_, _| Err(Error::from(io::ErrorKind::NotFound));
    let unclear: Propose = |a, p| match a.id {
        "codex" => Ok("REQUEST_CHANGES\none\ntwo".into()),
        _ => ask(a, p),
    };
    for (agent, check) in [
        (outside, assess as Check),
        (missing, assess),
        (unclear, assess),
        (ask, bad),
        (ask, slow),
    ] {
        let (result, found, _tmp) = retried(agent, check);
        assert!(result.is_err());
        assert_eq!(found.len(), 1);
        assert!(!found[0].1.join("failure.txt").exists());
    }
}

#[test]
fn a_long_reply_is_left_out_of_the_retry() {
    let agent: Propose = |a, p| match a.id {
        "codex" => Ok("APPROVE".into()),
        _ if !second(p) => Ok(ANSWER.replace("new", &"y".repeat(32768))),
        _ => {
            assert!(!p.contains("yyy") && !p.contains("PREVIOUS REPLY"));
            Ok(ANSWER.into())
        }
    };
    let (result, found, _tmp) = retried(agent, assess);
    result.unwrap();
    assert_eq!(found.len(), 2);
}

#[test]
fn run_flags_follow_the_team_once_and_in_order() {
    let flags = |list: &[&str]| {
        let tmp = Temp::new().unwrap();
        let mut args = fixture(&tmp.path.join("root"));
        args.splice(4..4, list.iter().map(OsString::from));
        let mode = Mode::take(&mut args);
        parse(&args).map(|_| (mode.protected, mode.retry))
    };
    assert_eq!(flags(&[]), Some((false, false)));
    assert_eq!(flags(&["--retry"]), Some((false, true)));
    assert_eq!(flags(&["--require-security"]), Some((true, false)));
    assert_eq!(
        flags(&["--require-security", "--retry"]),
        Some((true, true))
    );
    assert_eq!(flags(&["--retry", "--require-security"]), None);
    assert_eq!(flags(&["--retry", "--retry"]), None);
}

#[test]
fn a_tracked_task_reports_existing_and_new_paths_separately() {
    let tmp = Temp::new().unwrap();
    let (_, args) = request(&tmp, &["--create", "src/new.mjs"]);
    let run = parse(&args)
        .unwrap()
        .prepare(
            |_| Ok(("goal".into(), Some("issue=1\n".into()))),
            None,
            assess,
        )
        .unwrap();
    let mut report = Vec::new();
    run.describe(&mut report).unwrap();
    let report = String::from_utf8(report).unwrap();
    assert!(report.contains("issue=1\nfile=src/a.mjs\ncreate=src/new.mjs\nengineer="));
}
