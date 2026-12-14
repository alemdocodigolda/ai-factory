use super::super::process::Temp;
use super::*;

const TEAM: &str = "engineer dev-1 claude\nreviewer qa-1 codex\n";
const ANSWER: &str = "FILE src/a.mjs\nnew\nEND FILE";

fn fixture(root: &Path) -> Vec<OsString> {
    let source = Files::from([
        ("package.json".into(), "{}".into()),
        ("src/a.mjs".into(), "old\n".into()),
        ("src/b.mjs".into(), "PRIVATE".into()),
        ("tests/example.test.mjs".into(), "PRIVATE".into()),
    ]);
    project::save(root, &source).unwrap();
    let config = root.join("team");
    let test = root.join("check.mjs");
    fs::write(&config, TEAM).unwrap();
    fs::write(&test, "PRIVATE test").unwrap();
    vec![
        "--project".into(),
        root.into(),
        "--team".into(),
        config.into(),
        "--accept".into(),
        test.into(),
        "--file".into(),
        "src/a.mjs".into(),
        "free goal".into(),
    ]
}

#[test]
fn rejects_bad_roles_names_and_providers() {
    for invalid in [
        "",
        "engineer a codex",
        "reviewer a codex\nengineer b claude",
        "engineer a codex\nreviewer a claude",
        "engineer a codex\nengineer b claude",
        "engineer a codex\nreviewer b shell",
        "engineer a codex\nreviewer b claude --tools",
        "engineer a codex\nreviewer b claude\nextra",
        "engineer a: codex\nreviewer b claude",
    ] {
        assert!(scope::team(invalid).is_err());
    }
    let members = scope::team("engineer e codex\nreviewer r claude").unwrap();
    assert_eq!(members[0].adapter.id, "codex");
    assert_eq!(members[1].adapter.id, "claude");
}

#[test]
fn permits_only_explicit_normalized_sources_and_distinct_blocks() {
    let tmp = Temp::new().unwrap();
    let root = tmp.path.join("input");
    let mut args = fixture(&root);
    let base = Profile::Node.snapshot(&root).unwrap();
    let selected = scope::select(&base, &["src/a.mjs"]).unwrap();
    for invalid in [
        "FILE src/a.mjs\nold\nEND FILE",
        "FILE src/a.mjs\n \nEND FILE",
        "FILE src/b.mjs\nbad\nEND FILE",
        "FILE src/./a.mjs\nbad\nEND FILE",
        "FILE src/a.mjs\nbad",
        "FILE src/a.mjs\nbad\x1b\nEND FILE",
        "FILE tests/example.test.mjs\nbad\nEND FILE",
        "x\nEND FILE",
        "bad\nx\nEND FILE",
    ] {
        assert!(scope::candidate(&base, &selected, invalid).is_err());
    }
    assert!(scope::candidate(&base, &selected, &format!("{ANSWER}\n{ANSWER}")).is_err());
    args.splice(8..8, ["--file".into(), "src/b.mjs".into()]);
    let request = parse(&args).unwrap();
    let both = scope::select(&base, &request.files).unwrap();
    let reply = format!("{ANSWER}\nFILE src/b.mjs\nnext\nEND FILE");
    let changed = scope::candidate(&base, &both, &reply).unwrap();
    assert_eq!(changed[Path::new("src/b.mjs")], "next\n");
    assert_eq!(changed[Path::new("src/a.mjs")], "new\n");
    assert_eq!(changed[Path::new("tests/example.test.mjs")], "PRIVATE");
    args[8] = "--bad".into();
    assert!(parse(&args).is_none());
    args.remove(8);
    assert!(parse(&args).is_none());
}

#[test]
fn denies_non_sources_links_and_inline_tests() {
    let tmp = Temp::new().unwrap();
    let root = tmp.path.join("input");
    fixture(&root);
    let mut base = Profile::Node.snapshot(&root).unwrap();
    for invalid in [
        "src/../other",
        "src//x",
        "src/.hidden",
        "AGENTS.md",
        "/src/a.mjs",
        "src/a name",
    ] {
        base.insert(invalid.into(), "private".into());
        assert!(scope::select(&base, &[invalid]).is_err());
    }
    for text in ["#[test]", "#[cfg(test)]"] {
        base.insert("src/unit.rs".into(), text.into());
        assert!(scope::select(&base, &["src/unit.rs"]).is_err());
    }
    assert!(scope::select(&base, &["src/a.mjs", "src/a.mjs"]).is_err());
    assert!(scope::select(&base, &["tests/example.test.mjs"]).is_err());
    assert!(scope::select(&base, &["src/absent"]).is_err());
    std::os::unix::fs::symlink(root.join("team"), root.join("src/link.mjs")).unwrap();
    assert!(Profile::Node.snapshot(&root).is_err());
}

#[test]
fn bounds_context_and_response_sizes() {
    let base = Files::from([("src/a.mjs".into(), "x".repeat(32768))]);
    assert!(scope::select(&base, &["src/a.mjs"]).is_ok());
    let huge = Files::from([("src/a.mjs".into(), "x".repeat(32769))]);
    assert!(scope::select(&huge, &["src/a.mjs"]).is_err());
    let response = ANSWER.replace("new", &"y".repeat(65536 - ANSWER.len() + 3));
    assert!(scope::candidate(&base, &base, &response).is_ok());
    assert!(scope::candidate(&base, &base, &response.replacen('y', "yy", 1)).is_err());
}

fn ask(adapter: &Adapter, prompt: &str) -> io::Result<String> {
    assert!(!prompt.contains("PRIVATE"));
    assert!(prompt.contains("free goal"));
    if adapter.id == "claude" {
        assert!(prompt.contains("FILE src/a.mjs\nold\nEND FILE"));
        Ok(ANSWER.into())
    } else {
        assert!(prompt.contains("+++ b/src/a.mjs"));
        assert!(prompt.contains("-old\n+new"));
        Ok("APPROVE".into())
    }
}

fn assess(profile: Profile, path: &Path, test: &str) -> io::Result<ResultSet> {
    assert_eq!(profile, Profile::Node);
    assert_eq!(test, "PRIVATE test");
    Ok(ResultSet {
        passed: 3,
        satisfied: fs::read_to_string(path.join("src/a.mjs"))? == "new\n",
    })
}

fn exercise(agent: Propose, check: Check, expected: &str) -> String {
    let tmp = Temp::new().unwrap();
    let root = tmp.path.join("root");
    let args = fixture(&root);
    let original = Profile::Node.snapshot(&root).unwrap();
    let result = run(parse(&args).unwrap(), agent, check);
    assert_eq!(result.is_err(), expected == "failed");
    assert_eq!(Profile::Node.snapshot(&root).unwrap(), original);
    let dir = fs::read_dir(root.join(".factory"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let report = fs::read_to_string(dir.join("report.txt")).unwrap();
    assert!(report.contains(&format!("state={expected}")));
    assert!(!report.contains("free goal"));
    assert!(!report.contains("PRIVATE"));
    assert_eq!(
        dir.join("change.patch").exists(),
        expected == "review_required"
    );
    report
}

#[test]
fn swaps_adapters_and_stops_for_human_review() {
    let report = exercise(ask, assess, "review_required");
    for expected in [
        "engineer=dev-1 claude Anthropic",
        "reviewer=qa-1 codex OpenAI",
        "base_passed=3\nbase_satisfied=false",
        "candidate_passed=3\ncandidate_satisfied=true",
        "review=approved",
        "patch_sha256=",
    ] {
        assert!(report.contains(expected));
    }
    assert_eq!(report.matches("dispatch=").count(), 2);
}

#[test]
fn no_calls_after_satisfaction_or_bad_baseline() {
    let never = |_: &Adapter, _: &str| panic!("unexpected dispatch");
    let satisfied = |_: Profile, _: &Path, _: &str| {
        Ok(ResultSet {
            passed: 1,
            satisfied: true,
        })
    };
    let report = exercise(never, satisfied, "already_satisfied");
    assert!(report.contains("base_passed=1\nbase_satisfied=true"));
    assert!(!report.contains("dispatch="));
    exercise(never, |_, _, _| Err(Error::other("blocked")), "failed");
    exercise(
        never,
        |_, path, _| {
            fs::write(path.join("src/a.mjs"), "drift")?;
            assess(Profile::Node, path, "PRIVATE test")
        },
        "failed",
    );
}

#[test]
fn rejection_or_provider_failure_never_exports_a_patch() {
    let report = exercise(
        |a, p| {
            if a.id == "codex" {
                Ok("APPROVE with changes".into())
            } else {
                ask(a, p)
            }
        },
        assess,
        "failed",
    );
    assert!(report.contains("review=not_approved"));
    let report = exercise(
        |_, _| Err(Error::other("agent unavailable")),
        assess,
        "failed",
    );
    assert_eq!(report.matches("dispatch=").count(), 1);
}

#[test]
fn missing_acceptance_or_regression_stops_before_review() {
    let agent = |a: &Adapter, p: &str| {
        assert_eq!(a.id, "claude");
        ask(a, p)
    };
    let report = exercise(
        agent,
        |_, _, _| {
            Ok(ResultSet {
                passed: 1,
                satisfied: false,
            })
        },
        "failed",
    );
    assert!(report.contains("candidate_passed=1\ncandidate_satisfied=false"));
    let report = exercise(
        agent,
        |_, path, _| {
            let candidate = path.ends_with("candidate");
            Ok(ResultSet {
                passed: if candidate { 1 } else { 2 },
                satisfied: candidate,
            })
        },
        "failed",
    );
    assert!(report.contains("candidate_passed=1\ncandidate_satisfied=true"));
}
