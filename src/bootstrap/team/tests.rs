mod continuation;

use super::super::{Adapter, process::Temp, validate::Failure};

use super::*;

const TEAM: &str = "engineer dev-1 claude\nreviewer qa-1 codex\n";
const ANSWER: &str = "EDIT src/a.mjs\nold\nWITH\nnew\nEND EDIT";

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
        "EDIT src/a.mjs\nold\nWITH\nold\nEND EDIT",
        "EDIT src/a.mjs\nold\nWITH\n \nEND EDIT",
        "EDIT src/b.mjs\nPRIVATE\nWITH\nbad\nEND EDIT",
        "EDIT src/./a.mjs\nold\nWITH\nbad\nEND EDIT",
        "EDIT src/a.mjs\nold\nWITH\nbad",
        "EDIT src/a.mjs\nold\nWITH\nbad\x1b\nEND EDIT",
        "EDIT tests/example.test.mjs\nPRIVATE\nWITH\nbad\nEND EDIT",
        "FILE src/a.mjs\nbad\nEND FILE",
        "x\nEND EDIT",
        "bad\nx\nEND EDIT",
    ] {
        assert!(
            scope::edits(&base, &selected, invalid).is_err(),
            "{invalid}"
        );
    }
    assert!(scope::edits(&base, &selected, &format!("{ANSWER}\n{ANSWER}")).is_err());
    args.splice(8..8, ["--file".into(), "src/b.mjs".into()]);
    let request = parse(&args).unwrap();
    let both = scope::select(&base, &request.files).unwrap();
    let reply = format!("{ANSWER}\nEDIT src/b.mjs\nPRIVATE\nWITH\nnext\nEND EDIT");
    let changed = scope::edits(&base, &both, &reply).unwrap();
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

const CODE: &str = "fn two() -> u8 {\n    2\n}\n";
const HIDDEN: &str = "\n#[cfg(test)]\nmod tests;\n\n#[cfg(test)]\nmod more_tests {\n    #[test]\n    fn two() {}\n}\n";

fn embedded(text: &str) -> Files {
    Files::from([("src/unit.rs".into(), text.into())])
}

#[test]
fn hides_trailing_test_modules_and_restores_them_unchanged() {
    let base = embedded(&format!("{CODE}{HIDDEN}"));
    let selected = scope::select(&base, &["src/unit.rs"]).unwrap();
    assert_eq!(selected, embedded(CODE));
    assert_eq!(scope::inventory(&base).unwrap(), "src/unit.rs");
    let context = scope::context(&selected);
    assert_eq!(context, format!("FILE src/unit.rs\n{CODE}END FILE\n"));
    let task = scope::task_context(&base, &selected);
    assert!(task.starts_with(&context) && task.contains("Test modules are omitted."));
    assert_eq!(scope::task_context(&selected, &selected), context);
    let answer = "EDIT src/unit.rs\n    2\nWITH\n    1 + 1\nEND EDIT";
    let changed = scope::edits(&base, &selected, answer).unwrap();
    let expected = format!("{}{HIDDEN}", CODE.replace('2', "1 + 1"));
    assert_eq!(changed, embedded(&expected));
    let long = embedded(&format!(
        "{CODE}\n#[cfg(test)]\nmod tests {{\n{}}}\n",
        "    // x\n".repeat(5000)
    ));
    assert_eq!(scope::select(&long, &["src/unit.rs"]).unwrap(), selected);
}

#[test]
fn refuses_tests_that_cannot_be_separated() {
    for text in [
        HIDDEN.into(),
        format!("{CODE}{HIDDEN}{CODE}"),
        format!("{CODE}\n#[cfg(test)]\nfn helper() {{}}\n"),
        format!("{CODE}\n#[cfg(test)]\nmod tests; fn helper() {{}}\n"),
        format!("{CODE}\n#[cfg(test)]\nmod tests {{\n"),
        format!("{CODE}\n#[cfg(test)]\n"),
        format!("#[test]\n{CODE}{HIDDEN}"),
        format!("{CODE}\n    #[cfg(test)]\n    mod tests;\n{HIDDEN}"),
    ] {
        let result = scope::select(&embedded(&text), &["src/unit.rs"]);
        assert!(result.is_err(), "{text}");
    }
}

#[test]
fn refuses_new_code_that_detects_a_test_build() {
    let check = |old: &str, extra: &str| {
        let reply = format!("EDIT src/unit.rs\n{old}{CODE}WITH\n{extra}{CODE}END EDIT");
        let base = embedded(&format!("{old}{CODE}{HIDDEN}"));
        let selected = scope::select(&base, &["src/unit.rs"]).unwrap();
        scope::edits(&base, &selected, &reply).is_ok()
    };
    for extra in [
        "#[test]\n",
        "#[cfg(test)]\n",
        "#[ cfg ( test ) ]\n",
        "#[cfg(not(test))]\n",
        "#[cfg(any(not(unix), test))]\n",
        "#[cfg_attr(test, inline)]\n",
        "const FAKE: bool = cfg!(test);\n",
    ] {
        assert!(!check("", extra), "{extra}");
    }
    for extra in [
        "#[cfg(unix)]\nconst A: u8 = run(test);\n",
        "const A: u8 = run(test);\n",
        "// latest\n",
    ] {
        assert!(check("", extra), "{extra}");
    }
    let old = "const REAL: bool = cfg!(test);\n";
    assert!(check(old, &format!("{old}// kept\n")));
    assert!(!check(old, &format!("{old}{old}")));
}

#[test]
fn bounds_context_and_response_sizes() {
    let base = Files::from([("src/a.mjs".into(), "x".repeat(32768))]);
    assert!(scope::select(&base, &["src/a.mjs"]).is_ok());
    let huge = Files::from([("src/a.mjs".into(), "x".repeat(32769))]);
    assert!(scope::select(&huge, &["src/a.mjs"]).is_err());
    let small = Files::from([("src/a.mjs".into(), "old\n".into())]);
    let response = ANSWER.replace("new", &"y".repeat(65536 - ANSWER.len() + 3));
    assert!(scope::edits(&small, &small, &response).is_ok());
    assert!(scope::edits(&small, &small, &response.replacen('y', "yy", 1)).is_err());
}

fn edited(source: &str, answer: &str) -> io::Result<String> {
    let base = embedded(source);
    let answer = answer.replace("@", "EDIT src/unit.rs");
    let mut files = scope::edits(&base, &base, &answer)?;
    Ok(files.remove(Path::new("src/unit.rs")).unwrap())
}

#[test]
fn edits_change_only_the_quoted_lines() {
    let source = "a\n\n  b\nc\n  b2\nd\n\n";
    for (answer, expected) in [
        (
            "@\n  b\nWITH\n  x\n  y\nEND EDIT",
            "a\n\n  x\n  y\nc\n  b2\nd\n\n",
        ),
        ("@\nc\nWITH\nEND EDIT", "a\n\n  b\n  b2\nd\n\n"),
        (
            "@\na\nWITH\na\nnew\nEND EDIT",
            "a\nnew\n\n  b\nc\n  b2\nd\n\n",
        ),
        (
            "@\nd\nWITH\nc\nEND EDIT\n@\nc\nWITH\nd\nEND EDIT",
            "a\n\n  b\nd\n  b2\nc\n\n",
        ),
        (
            "@\na\n\nWITH\nz\nEND EDIT\n@\n  b\nWITH\ny\nEND EDIT",
            "z\ny\nc\n  b2\nd\n\n",
        ),
    ] {
        assert_eq!(edited(source, answer).unwrap(), expected, "{answer}");
    }
    assert_eq!(edited("a\nb", "@\nb\nWITH\nc\nEND EDIT").unwrap(), "a\nc\n");
}

#[test]
fn edits_refuse_missing_repeated_overlapping_or_ambiguous_quotes() {
    let source = "a\nb\na\nb\nlong line\nx\nx\nx\nWITH\ny\n";
    for bad in [
        "@\nabsent\nWITH\nz\nEND EDIT",
        "@\na\nWITH\nz\nEND EDIT",
        "@\nx\nx\nWITH\nz\nEND EDIT",
        "@\nlong\nWITH\nz\nEND EDIT",
        "@\n long line\nWITH\nz\nEND EDIT",
        "@\nWITH\nz\nEND EDIT",
        "@\n\nWITH\nz\nEND EDIT",
        "@\nWITH\ny\nWITH\nz\nEND EDIT",
        "@\nlong line\nz\nEND EDIT",
        "@\nb\nlong line\nWITH\nz\nEND EDIT\n@\nlong line\nWITH\nq\nEND EDIT",
        "@\nlong line\nWITH\nz\nEND EDIT\nexplanation",
        "Sure:\n@\nlong line\nWITH\nz\nEND EDIT",
    ] {
        assert!(edited(source, bad).is_err(), "{bad}");
    }
    let change = "@\na\nWITH\nz\nEND EDIT";
    assert!(edited("a\n\nb\n", change).is_ok());
    for bad in [
        "@\n\nWITH\nz\nEND EDIT",
        "@\nb\nWITH\nb\nEND EDIT\n@\na\nWITH\nz\nEND EDIT",
        "@\na\n\nb\nWITH\nEND EDIT",
        // Each edit changes its lines, but together they restore the original.
        "@\na\n\nWITH\na\nEND EDIT\n@\nb\nWITH\n\nb\nEND EDIT",
    ] {
        assert!(edited("a\n\nb\n", bad).is_err(), "{bad}");
    }
}

#[test]
fn case_sheets_accept_only_complete_changed_files() {
    let base = embedded("old\n");
    let sheet = |text: &str| scope::candidate(&base, &base, text);
    assert_eq!(
        sheet("FILE src/unit.rs\nnew\nEND FILE").unwrap(),
        embedded("new\n")
    );
    for bad in [
        "FILE src/unit.rs\nold\nEND FILE",
        "FILE src/unit.rs\n \nEND FILE",
        "FILE src/other.rs\nnew\nEND FILE",
        "FILE src/unit.rs\nnew",
        "x\nEND FILE",
        "bad\nx\nEND FILE",
        "EDIT src/unit.rs\nold\nWITH\nnew\nEND EDIT",
    ] {
        assert!(sheet(bad).is_err(), "{bad}");
    }
}

fn ask(adapter: &Adapter, prompt: &str) -> io::Result<String> {
    assert!(!prompt.contains("PRIVATE"));
    assert!(prompt.contains("free goal"));
    if adapter.id == "claude" {
        assert!(prompt.contains("FILE src/a.mjs\nold\nEND FILE"));
        assert!(prompt.contains("a line EDIT path") && prompt.contains("a line END EDIT"));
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
    scenario(TEAM, agent, check, expected)
}

fn scenario(config: &str, agent: Propose, check: Check, expected: &str) -> String {
    exercise_team(config, false, agent, check, expected)
}

fn exercise_team(
    config: &str,
    protected: bool,
    agent: Propose,
    check: Check,
    expected: &str,
) -> String {
    let tmp = Temp::new().unwrap();
    let root = tmp.path.join("root");
    let mut args = fixture(&root);
    if let Some(preset) = config.strip_prefix('@') {
        args[2] = "--preset".into();
        args[3] = preset.into();
    } else {
        fs::write(&args[3], config).unwrap();
    }
    let original = Profile::Node.snapshot(&root).unwrap();
    let result = run(
        parse(&args).unwrap(),
        Mode {
            protected,
            ..Mode::default()
        },
        Some(agent),
        check,
    );
    assert_eq!(result.is_err(), expected == "failed");
    assert_eq!(Profile::Node.snapshot(&root).unwrap(), original);
    let dir = fs::read_dir(root.join(".factory"))
        .unwrap()
        .find(|f| f.as_ref().unwrap().file_name() != "history-sequence-v1")
        .unwrap()
        .unwrap()
        .path();
    let report = fs::read_to_string(dir.join("report.txt")).unwrap();
    assert_eq!(report.matches("automatic_feedback=").count(), 1);
    assert!(!dir.join("feedback.tsv").exists());
    let signal = match evidence::field(&report, "stop_reason").ok() {
        Some("review_refused") => "changes_requested",
        Some("scope_refused" | "approval_refused") => "refused",
        Some("checks_failed") => "checks_failed",
        _ => expected,
    };
    assert!(report.ends_with(&format!("automatic_feedback={signal}\nstate={expected}\n")));
    let status = if report.contains("stop_reason=unknown") {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    };
    assert_eq!(
        feedback::start(&["--project".into(), root.into(), "--automatic".into()]),
        status
    );
    assert!(!report.contains("free goal"));
    assert!(!report.contains("PRIVATE"));
    assert!(!report.contains("PROJECT_HINT"));
    assert!(!report.contains("LOCAL_NOTE"));
    for id in ["product", "architect", "qa", "security", "release"] {
        let path = dir.join(format!("{id}.txt"));
        assert_eq!(
            path.is_file(),
            report.contains(&format!("{id}_decision=approved"))
        );
        if path.is_file() {
            assert_eq!(fs::read_to_string(path).unwrap(), "LOCAL_NOTE\n");
        }
    }
    assert_eq!(
        dir.join("change.patch").exists(),
        expected == "review_required"
    );
    report
}

#[test]
fn excludes_local_feedback_from_future_worker_requests() {
    let tmp = Temp::new().unwrap();
    let root = tmp.path.join("root");
    let args = fixture(&root);
    let dir = root.join(".factory/factory.Example123");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("note.txt"), "PRIVATE note").unwrap();
    fs::write(dir.join("feedback.tsv"), "observed=PRIVATE feedback\n").unwrap();
    // Both worker prompts go through ask(), which rejects the PRIVATE sentinel.
    run(parse(&args).unwrap(), Mode::default(), Some(ask), assess).unwrap();
}

#[test]
fn swaps_adapters_and_stops_for_human_review() {
    let report = exercise(ask, assess, "review_required");
    for expected in [
        "engineer=dev-1 claude Anthropic",
        "reviewer=qa-1 codex OpenAI",
        "base_passed=3\nbase_satisfied=false",
        "candidate_passed=3\ncandidate_satisfied=true",
        "quality=unsupported",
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

#[test]
fn accepts_only_ordered_subsets_and_bounded_guidance() {
    let extra =
        "engineer dev-1 claude | Use project vocabulary\nqa quality codex\nreviewer qa-1 codex";
    let team = scope::team(extra).unwrap();
    assert_eq!(team.len(), 3);
    for invalid in [
        "qa check codex\nreviewer r claude",
        "engineer e codex\nrelease rel claude",
        "engineer e codex\nqa q codex\nqa q2 codex\nreviewer r claude",
        "engineer e codex\nsecurity sec claude\nqa q codex\nreviewer r claude",
        "engineer e codex\nqa e claude\nreviewer r claude",
        "engineer e codex | \nreviewer r claude",
        "engineer e codex | a\tb\nreviewer r claude",
        "engineer e codex\nreviewer r claude\nother actor codex",
    ] {
        assert!(scope::team(invalid).is_err());
    }
    let note = |n| format!("engineer dev codex | {}\nreviewer r claude", "x".repeat(n));
    assert!(scope::team(&note(300)).is_ok());
    assert!(scope::team(&note(301)).is_err());
}

fn by_role(_: &Adapter, prompt: &str) -> io::Result<String> {
    let role = roles::ROLES
        .iter()
        .find(|r| prompt.starts_with(&format!("Role: {}\n", r.title)))
        .unwrap();
    assert!(prompt.contains(role.practice));
    assert!(prompt.contains("free goal"));
    assert!(!prompt.contains("PRIVATE"));
    assert!(!prompt.contains("LOCAL_NOTE"));
    let source = matches!(role.id, "architect" | "engineer");
    let diff = matches!(role.id, "qa" | "security" | "reviewer" | "release");
    assert_eq!(prompt.contains("FILE src/a.mjs\nold\nEND FILE"), source);
    assert_eq!(prompt.contains("+++ b/src/a.mjs"), diff);
    assert_eq!(prompt.contains("old"), source || diff);
    Ok(match role.id {
        "engineer" => ANSWER,
        "reviewer" => "APPROVE",
        _ => "APPROVE\nLOCAL_NOTE",
    }
    .into())
}

fn calls(report: &str) -> Vec<&str> {
    report
        .lines()
        .filter_map(|line| line.strip_prefix("dispatch="))
        .collect()
}

#[test]
fn selects_each_preset_in_order_and_keeps_supplemental_notes_local() {
    let default = scenario("@default", by_role, assess, "review_required");
    assert_eq!(calls(&default), ["engineer", "reviewer"]);
    let full = scenario("@full", by_role, assess, "review_required");
    assert_eq!(
        calls(&full),
        [
            "product",
            "architect",
            "engineer",
            "qa",
            "security",
            "reviewer",
            "release"
        ]
    );
    for id in ["product", "architect", "qa", "security", "release"] {
        assert!(full.contains(&format!("{id}_decision=approved")));
    }
}

#[test]
fn routes_project_guidance_to_its_selected_worker_only() {
    let subset = "engineer dev-1 claude\nsecurity sec codex | PROJECT_HINT\nreviewer qa-1 claude";
    let report = scenario(
        subset,
        |adapter, prompt| {
            let security = prompt.starts_with("Role: Security Engineer");
            assert_eq!(prompt.contains("PROJECT_HINT"), security);
            assert_eq!(adapter.id, if security { "codex" } else { "claude" });
            by_role(adapter, prompt)
        },
        assess,
        "review_required",
    );
    assert_eq!(calls(&report), ["engineer", "security", "reviewer"]);
}

#[test]
fn optional_role_denial_or_invalid_output_stops_the_pipeline() {
    let report = scenario(
        "@full",
        |_, _| Ok("REQUEST_CHANGES".into()),
        assess,
        "failed",
    );
    assert_eq!(calls(&report), ["product"]);
    assert!(report.contains("product_decision=not_approved"));
    let report = scenario(
        "@full",
        |adapter, prompt| {
            if prompt.starts_with("Role: Security Engineer") {
                return Ok("APPROVE".into());
            }
            by_role(adapter, prompt)
        },
        assess,
        "failed",
    );
    assert_eq!(
        calls(&report),
        ["product", "architect", "engineer", "qa", "security"]
    );
    let report = scenario(
        "@full",
        |adapter, prompt| {
            if prompt.starts_with("Role: Release Engineer") {
                return Err(Error::other("unavailable"));
            }
            by_role(adapter, prompt)
        },
        assess,
        "failed",
    );
    assert!(report.contains("review=approved"));
    assert_eq!(calls(&report).last(), Some(&"release"));
}

#[test]
fn invalid_team_never_creates_a_run() {
    let tmp = Temp::new().unwrap();
    let root = tmp.path.join("root");
    let args = fixture(&root);
    fs::write(&args[3], "product p codex\nengineer e claude").unwrap();
    assert!(
        run(
            parse(&args).unwrap(),
            Mode::default(),
            Some(|_, _| panic!("unexpected dispatch")),
            assess
        )
        .is_err()
    );
    assert!(!root.join(".factory").exists());
}

#[test]
fn local_task_records_cannot_become_issues_or_pilot_runs() {
    let dir = Temp::new().unwrap();
    let id = "factory.Example123";
    fs::create_dir_all(dir.path.join(".factory").join(id)).unwrap();
    let head = "b".repeat(40);
    let common = format!(
        "local_task=local:81\nbase_sha256={}\nstate=failed\n",
        "a".repeat(64)
    );
    let local = format!("profile=Rust\n{common}");
    let issue = format!("issue=81\nrepository=team/tool\nrevision={head}\nbranch=main\n{local}");
    let pilot = format!("task=factory version\n{common}");
    for report in [&local, &issue, &pilot] {
        assert_eq!(board::task_key(report, id), (id.into(), None));
        let other = "factory.Other12345";
        assert_eq!(board::task_key(report, other), (other.into(), None));
    }
    let profile = |report: &str| board::completed_profile(report, std::time::SystemTime::now());
    assert_eq!(profile(&local).unwrap(), "Rust");
    let refusal = board::allows_delivery(&dir.path, id, &local).unwrap_err();
    assert!(refusal.to_string().contains("local"));
    for report in [&issue, &pilot] {
        assert!(profile(report).is_err());
        assert!(board::issue_revision(report).is_none());
        assert!(board::allows_delivery(&dir.path, id, report).is_err());
    }
}

#[test]
fn team_requires_one_goal_and_exact_operator_flags() {
    let dir = Temp::new().unwrap();
    let mut args = fixture(&dir.path.join("root"));
    for i in [0, 4, 6, 8] {
        let saved = std::mem::replace(&mut args[i], "".into());
        assert!(parse(&args).is_none());
        args[i] = saved;
    }
    args[8] = "--local-task".into();
    assert!(parse(&args).is_none());
    args.push("81".into());
    assert!(matches!(parse(&args).unwrap().goal, Goal::Local("81")));
    args.truncate(8);
    args.extend(["--issue".into(), "1".into()]);
    assert!(matches!(parse(&args).unwrap().goal, Goal::Issue(1)));
}

fn assert_usage(path: &Path, stages: &str, report: &str) {
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        fs::metadata(path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let mut expected = format!("{}\n", stages.lines().next().unwrap());
    for role in calls(report) {
        let source = match role {
            "engineer" => "claude\tAnthropic",
            "reviewer" => "codex\tOpenAI",
            _ => panic!("unexpected role"),
        };
        expected.push_str(&format!("worker\t{role}\t{source}\t-\t-\t-\t-\t-\t-\t-\n"));
    }
    assert_eq!(project::regular(path).unwrap(), expected);
}

#[test]
fn history_counter_failure_preserves_calls_and_review() {
    let tmp = Temp::new().unwrap();
    let root = tmp.path.join("root");
    let args = fixture(&root);
    let parent = project::factory_dir(&root).unwrap();
    let path = parent.join("history-sequence-v1");
    std::os::unix::fs::symlink(&args[3], &path).unwrap();
    run(parse(&args).unwrap(), Mode::default(), Some(ask), assess).unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), TEAM);
    let ids = board::ids(&root).unwrap();
    assert_eq!(ids.len(), 1);
    let (report, _) = evidence::read_report(&root, &ids[0]).unwrap();
    assert_eq!(calls(&report), ["engineer", "reviewer"]);
    assert!(report.contains("review=approved\n"));
    assert_eq!(delivery::gates(&report).unwrap(), Profile::Node);
}

#[test]
fn stage_records_are_private_ordered_and_separate_from_delivery() {
    let tmp = Temp::new().unwrap();
    let root = tmp.path.join("root");
    let args = fixture(&root);
    let check: Check = |_, _, _| {
        Ok(ResultSet {
            passed: 3,
            satisfied: true,
        })
    };
    run(parse(&args).unwrap(), Mode::default(), Some(ask), assess).unwrap();
    run(
        parse(&args).unwrap(),
        Mode::default(),
        Some(|_, _| panic!("unexpected worker")),
        check,
    )
    .unwrap();
    run(
        parse(&args).unwrap(),
        Mode::default(),
        Some(|_, _| Err(Error::other("PRIVATE"))),
        assess,
    )
    .unwrap_err();
    let dirs = fs::read_dir(root.join(".factory"))
        .unwrap()
        .filter(|f| f.as_ref().unwrap().file_name() != "history-sequence-v1")
        .collect::<io::Result<Vec<_>>>()
        .unwrap();
    assert_eq!(dirs.len(), 3);
    for dir in dirs {
        let text = project::regular(&dir.path().join("stages-v1.tsv")).unwrap();
        let report = project::regular(&dir.path().join("report.txt")).unwrap();
        let id = dir.file_name();
        let history = dir
            .path()
            .join(format!("history-{}.tsv", id.to_str().unwrap()));
        let dated = project::regular(&history).unwrap();
        assert!(
            dated
                .lines()
                .next()
                .unwrap()
                .ends_with(&format!("\trun\t{}\t-", id.to_str().unwrap()))
        );
        assert_eq!(dated.matches("\tstart\t-\n").count(), 1);
        assert_eq!(
            evidence::field(&report, "proposal_ready_utc_ms")
                .is_ok_and(|value| value.parse::<u64>().unwrap() > 0),
            report.contains("state=review_required")
        );
        assert!(!dated.contains("PRIVATE") && !dated.contains("free goal"));
        let usage = dir
            .path()
            .join(format!("usage-{}.tsv", id.to_str().unwrap()));
        assert_usage(&usage, &text, &report);
        assert!(text.starts_with(&format!(
            "v1\trun\t{}\t-\nbegin\tbase\t-\t-\n",
            id.to_str().unwrap()
        )));
        // The exact header above includes a random ID that may itself contain "old" or "new".
        let (_, events) = text.split_once('\n').unwrap();
        assert!(!events.contains("PRIVATE") && !events.contains("old") && !events.contains("new"));
        let stages: Vec<_> = text.lines().filter(|s| s.starts_with("begin")).collect();
        if report.contains("state=already_satisfied") {
            assert!(dated.contains("\tskip\tworkers\n"));
            assert!(dated.ends_with("\tskip\tcandidate\n"));
            assert_eq!(stages.len(), 1);
            assert!(text.ends_with("skip\tworkers\nskip\tcandidate\n"));
        } else if report.contains("state=failed") {
            assert!(dated.ends_with("\tend\tengineer\n"));
            assert_eq!(stages.len(), 2);
            assert!(text.contains("end\tfailed\t"));
        } else {
            assert!(dated.ends_with("\tend\treviewer\n"));
            assert_eq!(
                stages,
                [
                    "begin\tbase\t-\t-",
                    "begin\tworker\tengineer\tclaude",
                    "begin\tcandidate\t-\t-",
                    "begin\tworker\treviewer\tcodex"
                ]
            );
            assert_eq!(text.matches("end\tok\t").count(), 4);
            for modified in [None, Some("begin"), Some("v9\\tPRIVATE")] {
                let path = dir.path().join("stages-v1.tsv");
                match modified {
                    None => fs::remove_file(path).unwrap(),
                    Some(value) => fs::write(path, value).unwrap(),
                }
                let unchanged = project::regular(&dir.path().join("report.txt")).unwrap();
                assert_eq!(unchanged, report);
                assert_eq!(delivery::gates(&unchanged).unwrap(), Profile::Node);
            }
        }
        for line in text.lines().filter(|s| s.starts_with("end\t")) {
            assert!(line.split('\t').next_back().unwrap().parse::<u64>().is_ok());
        }
    }
}

const PROTECTED_TEAM: &str = "engineer e codex\nsecurity s claude\nreviewer r claude";

#[test]
fn protected_security_approves_the_exact_tested_diff_before_final_review() {
    let report = exercise_team(
        PROTECTED_TEAM,
        true,
        |a, prompt| {
            if prompt.starts_with("Role: Security Engineer") {
                for scope in ["process lifetime", "environment", "output privacy"] {
                    assert!(prompt.contains(scope));
                }
            }
            by_role(a, prompt)
        },
        assess,
        "review_required",
    );
    assert_eq!(calls(&report), ["engineer", "security", "reviewer"]);
    assert!(report.contains("candidate_satisfied=true\nquality=unsupported\ndispatch=security\n"));
    assert!(report.contains("security_decision=approved\ndispatch=reviewer\nreview=approved"));
    assert!(report.contains("security_required=true\n"));
    assert_eq!(
        evidence::field(&report, "security_patch_sha256").unwrap(),
        evidence::field(&report, "patch_sha256").unwrap()
    );
    assert_eq!(delivery::gates(&report).unwrap(), Profile::Node);
    let unchanged = scenario(PROTECTED_TEAM, by_role, assess, "review_required");
    assert!(!unchanged.contains("security_required="));
    assert!(!unchanged.contains("security_patch_sha256="));
    assert!(delivery::gates(&unchanged).is_ok());
}

#[test]
fn protected_security_failures_stop_before_review() {
    let cases: [(Propose, &str); 3] = [
        (
            |a, p| {
                if a.id == "claude" {
                    Ok("REQUEST_CHANGES".into())
                } else {
                    by_role(a, p)
                }
            },
            "not_approved",
        ),
        (
            |a, p| {
                if a.id == "claude" {
                    Ok("APPROVE".into())
                } else {
                    by_role(a, p)
                }
            },
            "not_approved",
        ),
        (
            |a, p| {
                if a.id == "claude" {
                    Err(Error::other("PRIVATE"))
                } else {
                    by_role(a, p)
                }
            },
            "unavailable",
        ),
    ];
    for (ask, reason) in cases {
        let report = exercise_team(PROTECTED_TEAM, true, ask, assess, "failed");
        assert_eq!(calls(&report), ["engineer", "security"]);
        assert_eq!(
            evidence::field(&report, "security_decision").unwrap(),
            reason
        );
    }
    let report = exercise_team(
        PROTECTED_TEAM,
        true,
        by_role,
        |_, _, _| {
            Ok(ResultSet {
                passed: 1,
                satisfied: true,
            })
        },
        "already_satisfied",
    );
    assert!(calls(&report).is_empty());
    assert!(!report.contains("security_decision="));
}

#[test]
fn stops_depend_on_the_actual_failed_stage_and_never_repeat_work() {
    let bad: Check = |_, _, _| Err(Error::other("PRIVATE_OUTPUT"));
    let fixtures: [(Propose, Check, &str, &str, usize); 7] = [
        (
            |_, _| Err(Error::new(io::ErrorKind::NotFound, "PRIVATE_PATH")),
            assess,
            "engineer",
            "provider_unavailable",
            1,
        ),
        (
            |_, _| Err(Error::new(io::ErrorKind::TimedOut, "PRIVATE_TIMEOUT")),
            assess,
            "engineer",
            "timeout",
            1,
        ),
        (
            |_, _| Err(Error::other("PRIVATE unknown")),
            assess,
            "engineer",
            "unknown",
            1,
        ),
        (
            |_, _| Ok("PRIVATE_REPLY".into()),
            assess,
            "engineer",
            "invalid_response",
            1,
        ),
        (
            |_, _| Ok("EDIT src/b.mjs\nPRIVATE\nWITH\nPRIVATE_NEW\nEND EDIT".into()),
            assess,
            "engineer",
            "scope_refused",
            1,
        ),
        (ask, bad, "base", "checks_failed", 0),
        (
            |a, p| {
                if a.id == "codex" {
                    Ok("REQUEST_CHANGES".into())
                } else {
                    ask(a, p)
                }
            },
            assess,
            "reviewer",
            "review_refused",
            2,
        ),
    ];
    for (provider, check, stage, reason, calls) in fixtures {
        let report = exercise(provider, check, "failed");
        assert_eq!(report.matches("dispatch=").count(), calls);
        assert!(
            report.contains(&format!("stop_stage={stage}\nstop_reason={reason}\n")),
            "{stage} {reason}"
        );
    }
    let report = exercise(ask, assess, "review_required");
    assert!(!report.contains("stop_"));
}
