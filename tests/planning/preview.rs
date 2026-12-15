use super::*;

const ROUTES: &str = "codex@OpenAI,claude@Anthropic";
const RUN: &str = "--project . --preset default --accept case.mjs --file src/a.mjs PRIVATE_GOAL";
const PLAN: &str = "--project . --profile node --preset full --issue 13";

fn preview(
    p: &Project,
    stage: &str,
    lang: &str,
    cap: &str,
    options: &str,
    action: &str,
    success: bool,
) -> String {
    let output = p
        .cli()
        .env("FACTORY_USAGE", "structured")
        .args([
            "preview",
            stage,
            "--lang",
            lang,
            "--baseline",
            "full",
            "--max-calls",
            cap,
            "--allow",
            ROUTES,
            "--limit",
            ROUTES,
        ])
        .args(options.split_ascii_whitespace())
        .arg("--")
        .args(action.split_ascii_whitespace())
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        output.status.success(),
        success,
        "{text} {:?}",
        output.stderr
    );
    for marker in ["PRIVATE", "SELECTED_SOURCE", "Allow counting", "src/a.mjs"] {
        assert!(!text.contains(marker));
        assert!(!String::from_utf8_lossy(&output.stderr).contains(marker));
    }
    assert_eq!(text.contains("selection_sha256="), success, "{text}");
    assert!(!p.0.join("online").exists());
    text
}

fn hash(text: &str) -> &str {
    let id = text
        .lines()
        .find_map(|s| s.strip_prefix("selection_sha256="))
        .unwrap();
    assert_eq!(id.len(), 64);
    id
}
fn local(p: &Project) {
    fs::write(
        p.0.join("issue"),
        "team/tool\nmain\nabc\n13\nAllow counting\n",
    )
    .unwrap();
    fs::write(p.0.join("case.mjs"), "PRIVATE_TEST").unwrap();
    p.stub("gh", ": > \"$HOME/online\"\nexit 1");
}

#[test]
fn preview_keeps_a_call_ceiling_separate_from_cost_and_observed_savings() {
    let p = Project::new();
    local(&p);
    for (lang, phrase) in [("pt", "Limite de chamadas"), ("en", "Call ceiling")] {
        let run = preview(&p, "run", lang, "2", "--defaults", RUN, true);
        for expected in [
            phrase,
            "baseline=7 proposed=2",
            "engineer-01",
            "codex@OpenAI",
            "reviewer-01",
            "claude@Anthropic",
            "model=client-default",
            "scope=source",
            "scope=diff",
            "usage=unknown",
        ] {
            assert!(run.contains(expected), "{expected} {run}");
        }
        let plan = preview(
            &p,
            "plan",
            lang,
            "2",
            "--defaults --issue-file issue",
            PLAN,
            true,
        );
        assert!(plan.contains("baseline=2 proposed=2"));
        assert!(plan.contains("product-01") && plan.contains("architect-01"));
        assert!(!plan.contains("engineer-01"));
    }
    for (cap, opts, reason) in [
        ("1", "--defaults", "call_limit"),
        ("2", "", "unresolved"),
        ("2", "--defaults --max-cost 1", "financial_cap"),
    ] {
        let text = preview(&p, "run", "en", cap, opts, RUN, false);
        assert!(text.contains(reason), "{text}");
    }
    assert!(!p.0.join(".factory").exists());
    assert!(!p.0.join("calls").exists());
}

#[test]
fn preview_binds_the_project_inputs_limits_instructions_and_model() {
    let p = Project::new();
    local(&p);
    let at = |stage: &str, opt: &str, cap: &str| preview(&p, "run", "pt", cap, opt, stage, true);
    let id = |stage: &str, opt: &str, cap: &str| hash(&at(stage, opt, cap)).to_owned();
    let default = id(RUN, "--defaults", "2");
    assert_eq!(id(RUN, "--defaults", "2"), default);
    fs::create_dir(p.0.join(".git")).unwrap();
    let revision = id(RUN, "--defaults", "2");
    assert_ne!(revision, default);
    p.stub("git", "echo changed");
    assert_ne!(revision, id(RUN, "--defaults", "2"));
    let q = Project::new();
    local(&q);
    assert_ne!(
        hash(&preview(&q, "run", "pt", "2", "--defaults", RUN, true)),
        default
    );
    let pin = "--defaults --model reviewer=claude-sonnet-4-6";
    assert!(at(RUN, pin, "2").contains("model=claude-sonnet-4-6"));
    for alt in [
        id(RUN, pin, "2"),
        id(RUN, "--defaults --attempt first", "2"),
        id(RUN, "--defaults", "3"),
        id(&RUN.replace("a.mjs", "b.mjs"), "--defaults", "2"),
        id(&RUN.replace("PRIVATE_GOAL", "another"), "--defaults", "2"),
    ] {
        assert_ne!(default, alt);
    }
    for path in ["src/a.mjs", "case.mjs", "tests/private.mjs"] {
        let file = p.0.join(path);
        let before = read(&file);
        fs::write(&file, "different").unwrap();
        assert_ne!(default, id(RUN, "--defaults", "2"));
        fs::write(file, before).unwrap();
    }
    let file = p.0.join("team");
    let team = "engineer dev codex | PRIVATE_NOTE\nreviewer rev claude\n";
    fs::write(&file, team).unwrap();
    let cmd = RUN.replace("--preset default", "--team team");
    let original = id(&cmd, "--defaults", "2");
    for other in [
        team.replace("NOTE", "NEW"),
        team.replace("codex", "claude"),
        team.replace("dev", "new-dev"),
    ] {
        fs::write(&file, other).unwrap();
        assert_ne!(id(&cmd, "--defaults", "2"), original);
    }
    let full = RUN.replace("default", "full");
    let protected = at(&full, "--defaults --require-security", "7");
    assert!(protected.contains("role=security"));
    assert_ne!(hash(&protected), id(&full, "--defaults", "7"));
    preview(
        &p,
        "run",
        "pt",
        "2",
        "--defaults --require-security",
        RUN,
        false,
    );
    for o in [
        "--defaults --model engineer=unknown",
        "--defaults --model qa=bad",
        "--defaults --attempt bad/id",
        "--defaults --defaults",
        "--defaults --attempt - --attempt 2",
        "--model x",
        "--defaults --recommend reviewer task --left a --right b",
        "--model reviewer=x --recommend reviewer task --left a --right b --prefer cost",
        "--defaults --recommend reviewer task --left a --right b --prefer duration",
        "--attempt",
        "--attempt a_b",
        "--attempt aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "--bad x",
        "--model reviewer=x --model reviewer=x",
    ] {
        preview(&p, "run", "en", "2", o, RUN, false);
    }
    assert!(preview(&p, "plan", "en", "2", "--defaults", PLAN, false).contains("incomplete"));
    assert!(!p.0.join(".factory").exists());
    assert!(!p.0.join("calls").exists());
}

#[test]
fn planned_preview_validates_the_offline_issue_plan_and_test_before_selection() {
    let p = Project::new();
    let (dir, plan) = p.prepare("node", "src/a.mjs");
    local(&p);
    let id = dir.file_name().unwrap().to_str().unwrap();
    let opt = "--defaults --issue-file issue";
    let args = format!("--project . --preset full --plan {id} --approve {plan}");
    let qa = preview(&p, "qa", "pt", "1", opt, &args, true);
    assert!(qa.contains("baseline=1 proposed=1") && qa.contains("role=qa"));
    assert!(!dir.join("review.txt").exists());
    preview(
        &p,
        "qa",
        "pt",
        "1",
        opt,
        &args.replace(&plan, "wrong"),
        false,
    );
    preview(
        &p,
        "qa",
        "pt",
        "1",
        opt,
        &args.replace("full", "default"),
        false,
    );
    let cmd = RUN.replace("PRIVATE_GOAL", "--issue 13");
    let manual = preview(&p, "run", "en", "2", opt, &cmd, true);
    let path = p.0.join("issue");
    fs::write(&path, "team/tool\nmain\nabc\n13\nPRIVATE_GOAL").unwrap();
    assert_ne!(
        hash(&manual),
        hash(&preview(&p, "run", "en", "2", opt, &cmd, true))
    );
    preview(&p, "qa", "pt", "1", opt, &args, false);
    fs::write(&path, "team/tool\nmain\nabc\n13\nAllow counting").unwrap();
    let test = dir.join("acceptance.test.mjs");
    let review = dir.join("review.txt");
    fs::write(&test, "PRIVATE_TEST").unwrap();
    fs::write(
        &review,
        format!("plan_sha256={plan}\nacceptance_sha256={}\n", digest(&test)),
    )
    .unwrap();
    let cmd = args
        .replace(&plan, &digest(&review))
        .replace("full", "default");
    let run = preview(&p, "run", "en", "2", opt, &cmd, true);
    assert!(run.contains("workflow_baseline=2+1+7 workflow_proposed=2+1+2"));
    fs::write(&test, "changed").unwrap();
    preview(&p, "run", "en", "2", opt, &cmd, false);
    preview(&p, "qa", "pt", "1", opt, &args, false);
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\n");
    assert_eq!(p.plans().len(), 1);
}

#[test]
fn preview_requires_eligible_workers_and_local_inputs() {
    let p = Project::new();
    local(&p);
    let args = |route: &str| {
        format!(
            "preview run --lang pt --baseline full --max-calls 2 --allow {route} --limit {ROUTES} --defaults -- {RUN}"
        )
    };
    for bad in [
        format!(
            "preview plan --lang pt --baseline default --max-calls 2 --allow {ROUTES} --limit {ROUTES} --defaults --issue-file issue -- {PLAN}"
        ),
        args(ROUTES).replace("--defaults --", "--defaults --recommend --"),
        args("none"),
        args("local"),
        args("codex@OpenAI"),
        args("unknown"),
        args(ROUTES).replace("pt", "xx"),
        args(ROUTES).replace("full", "unknown"),
        args(ROUTES).replace("run", "unknown"),
        args(ROUTES).replace("--max-calls", "--unknown"),
        args(ROUTES).replace(" 2 ", " bad "),
        args(ROUTES).replace(" -- ", " "),
        String::from("preview"),
    ] {
        let out = p.cli().args(bad.split_ascii_whitespace()).output().unwrap();
        assert!(!out.status.success(), "{bad}");
        assert!(!String::from_utf8_lossy(&out.stdout).contains("selection_sha256"));
    }
    preview(
        &p,
        "run",
        "pt",
        "2",
        "--defaults --issue-file issue",
        RUN,
        false,
    );
    preview(
        &p,
        "plan",
        "pt",
        "2",
        "--defaults --require-security --issue-file issue",
        PLAN,
        false,
    );
    assert!(!p.0.join("calls").exists());
}
