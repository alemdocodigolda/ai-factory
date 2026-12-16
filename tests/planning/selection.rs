#[path = "local_run.rs"]
pub(super) mod local_run;
use super::*;

const BOTH: &str = "codex@OpenAI,claude@Anthropic";

pub(super) fn project() -> Project {
    let p = Project::new();
    let issue = p.0.join("issue.txt");
    fs::write(&issue, "team/tool\nmain\nabc\n13\nAllow counting\n").unwrap();
    fs::set_permissions(issue, fs::Permissions::from_mode(0o600)).unwrap();
    p
}

pub(super) fn stage<'a>(name: &'a str, cap: &'a str) -> Vec<&'a str> {
    vec![
        name,
        "--lang",
        "en",
        "--baseline",
        "full",
        "--max-calls",
        cap,
        "--allow",
        BOTH,
        "--limit",
        BOTH,
        "--defaults",
        "--issue-file",
        "issue.txt",
        "--",
        "--project",
        ".",
    ]
}
pub(super) fn plan() -> Vec<&'static str> {
    let mut args = stage("plan", "2");
    args.extend(["--profile", "node", "--preset", "full", "--issue", "13"]);
    args
}

pub(super) fn command(p: &Project, approval: &str, args: &[&str]) -> Command {
    let mut cmd = p.cli();
    cmd.args(["select", "--approve", approval]).args(args);
    cmd
}

pub(super) fn result(cmd: &mut Command, code: i32) -> String {
    let out = cmd.output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    for raw in [
        "PRIVATE_CONTENT",
        "Allow counting",
        "Count distinct names",
        "PRIVATE_HINT",
    ] {
        assert!(!text.contains(raw));
    }
    assert_eq!(out.status.code(), Some(code), "{text}");
    text
}

#[test]
fn unapproved_selection_cannot_start_a_client_or_refresh_an_issue() {
    let p = project();
    p.stub("gh", r#"echo called > "$HOME/github"; exit 1"#);
    let args = plan();
    result(&mut command(&p, &"a".repeat(64), &args), 1);
    result(p.cli().arg("select").args(&args), 2);
    result(p.cli().arg("select"), 2);
    result(&mut command(&p, "../tampered", &args), 2);
    for marker in ["calls", "github", ".factory"] {
        assert!(!p.0.join(marker).exists());
    }
}

#[test]
fn simultaneous_approvals_authorise_only_one_stage() {
    use std::process::Stdio;
    let p = project();
    let args = plan();
    let hash = preview(&p, &args);
    let launch = || {
        command(&p, &hash, &args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    };
    let mut both = [launch(), launch()].map(|mut c| c.wait().unwrap().code().unwrap());
    both.sort();
    assert_eq!(both, [0, 1]);
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\n");
    assert_eq!(p.plans().len(), 1);
}

pub(super) fn value<'a>(text: &'a str, key: &str) -> &'a str {
    text.lines()
        .find_map(|line| line.strip_prefix(key))
        .unwrap()
}

pub(super) fn preview(p: &Project, args: &[&str]) -> String {
    let out = result(p.cli().arg("preview").args(args), 0);
    value(&out, "selection_sha256=").into()
}

pub(super) fn record(p: &Project, hash: &str) -> String {
    let path = p.0.join(format!(".factory/selection-{hash}.tsv"));
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
    let text = read(path);
    assert_eq!(value(&text, "selection_sha256="), hash);
    for marker in [
        "PRIVATE",
        "src/a.mjs",
        "Allow counting",
        "Count distinct names",
        "APPROVE",
        "REQUEST_CHANGES",
    ] {
        assert!(!text.contains(marker));
    }
    text
}

pub(super) fn planned<'a>(step: &'a str, id: &'a str, approval: &'a str) -> Vec<&'a str> {
    let (cap, preset) = if step == "qa" {
        ("1", "full")
    } else {
        ("2", "default")
    };
    let mut args = stage(step, cap);
    args.extend(["--preset", preset, "--plan", id, "--approve", approval]);
    args
}

#[test]
fn separate_plan_and_qa_approvals_pin_the_exact_attempt_and_review() {
    let p = project();
    let args = plan();
    let first = preview(&p, &args);
    assert!(!p.0.join("calls").exists());
    result(&mut command(&p, &first, &args), 0);
    let dir = p.plans()[0].parent().unwrap().to_owned();
    let id = dir.file_name().unwrap().to_str().unwrap();
    let scope = digest(&dir.join("plan.txt"));
    let receipt = record(&p, &first);
    assert_eq!(value(&receipt, "profile="), "Node");
    assert_eq!(value(&receipt, "max_calls="), "2");
    for field in ["context_sha256=", "checks_sha256=", "environment_sha256="] {
        assert_eq!(value(&receipt, field).len(), 64);
    }
    assert_eq!(value(&receipt, "trace="), format!("v1\tplan\t{id}\t{id}"));
    assert_eq!(value(&receipt, "output_sha256="), scope);
    assert!(receipt.contains("assignment=product\tproduct-01\tcodex\tOpenAI\t-\t"));
    assert!(receipt.contains("dispatch=architect\tarchitect-01\tclaude\tAnthropic\t-\n"));
    assert_eq!(
        value(&receipt, "stages_sha256="),
        digest(&dir.join("stages-v1.tsv"))
    );
    assert_eq!(
        value(&receipt, "usage_sha256="),
        digest(&dir.join(format!("usage-{id}.tsv")))
    );
    assert!(receipt.ends_with("state=complete\n"));
    result(&mut command(&p, &first, &args), 1);
    assert_eq!(record(&p, &first), receipt);
    let args = planned("qa", id, &scope);
    let second = preview(&p, &args);
    assert_ne!(first, second);
    result(&mut command(&p, &first, &args), 1);
    result(&mut command(&p, &second, &planned("qa", id, &first)), 1);
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\n");
    let probe = "ACCEPTANCE\nimport test from 'node:test';\ntest('check',()=>{});";
    result(command(&p, &second, &args).env("CODEX", probe), 0);
    result(command(&p, &second, &args).env("CODEX", probe), 1);
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\n");
    let receipt = record(&p, &second);
    assert_eq!(
        value(&receipt, "output_sha256="),
        digest(&dir.join("review.txt"))
    );
    let attempt = value(&receipt, "trace=").split('\t').nth(2).unwrap();
    assert_eq!(
        value(&receipt, "trace="),
        format!("v1\tqa\t{attempt}\t{id}")
    );
    assert_eq!(
        value(&receipt, "stages_sha256="),
        digest(&dir.join(format!("qa-{attempt}.tsv")))
    );
    assert_eq!(digest(&dir.join("plan.txt")), scope);
}

#[test]
fn reject_revised_inputs_budget_route_and_cross_project_consent_before_dispatch() {
    let p = project();
    let other = project();
    let args = plan();
    let hash = preview(&p, &args);
    result(&mut command(&other, &hash, &args), 1);
    for (flag, value) in [
        ("--max-calls", "1"),
        ("--allow", "codex@OpenAI"),
        ("--limit", "none"),
        ("--max-calls", "3"),
    ] {
        let mut changed = args.clone();
        let pos = changed.iter().position(|k| *k == flag).unwrap();
        changed[pos + 1] = value;
        result(&mut command(&p, &hash, &changed), 1);
    }
    let mut cap = args.clone();
    cap.splice(11..11, ["--max-cost", "1"]);
    result(&mut command(&p, &hash, &cap), 1);
    fs::write(p.0.join("src/a.mjs"), "changed").unwrap();
    result(&mut command(&p, &hash, &args), 1);
    fs::write(p.0.join("src/a.mjs"), "PRIVATE_CONTENT").unwrap();
    result(command(&p, &hash, &args).env("GOAL", "Changed remotely"), 1);
    assert!(record(&p, &hash).ends_with("stop_reason=approval_refused\nstate=failed\n"));
    result(&mut command(&p, &hash, &args), 1);
    assert!(!p.0.join("calls").exists());
    assert!(!other.0.join("calls").exists());
}

#[test]
fn wrong_team_or_new_guidance_needs_a_fresh_eligible_selection() {
    let p = project();
    let args = plan();
    let first = preview(&p, &args);
    let mut changed = args.clone();
    let index = changed.iter().position(|a| *a == "--preset").unwrap();
    changed.splice(index..=index + 1, ["--team", "team.txt"]);
    let team = "product lead claude | PRIVATE_HINT\narchitect design codex\nengineer e codex\nreviewer r claude\n";
    fs::write(p.0.join("team.txt"), team).unwrap();
    result(&mut command(&p, &first, &changed), 1);
    let reviewed = preview(&p, &changed);
    fs::write(
        p.0.join("team.txt"),
        team.replace("PRIVATE_HINT", "Changed"),
    )
    .unwrap();
    result(&mut command(&p, &reviewed, &changed), 1);
    assert!(!p.0.join("calls").exists());
    let hash = preview(&p, &changed);
    result(
        command(&p, &hash, &changed)
            .env("CLAUDE", "APPROVE\nCount distinct names")
            .env("CODEX", "APPROVE\nsrc/a.mjs"),
        0,
    );
    assert_eq!(read(p.0.join("calls")), "claude\ncodex\n");
    assert!(read(p.0.join("claude")).contains("Project guidance: Changed\n"));
    let text = record(&p, &hash);
    assert!(text.contains("dispatch=product\tlead\tclaude\tAnthropic\t-\n"));
    assert!(!text.contains("Changed"));
}

#[test]
fn stop_the_stage_when_the_first_worker_refuses_fails_or_loses_the_next_client() {
    for (script, status) in [
        ("echo REQUEST_CHANGES", "result=refused"),
        ("exit 1", "client_status=failed"),
        (
            r#"/bin/chmod 600 "$HOME/bin/claude"; printf %s "$CODEX""#,
            "blocked=identity",
        ),
        (
            r#"echo '# replaced' >> "$HOME/bin/claude"; printf %s "$CODEX""#,
            "blocked=identity",
        ),
    ] {
        let p = project();
        p.stub("codex", script);
        let args = plan();
        let hash = preview(&p, &args);
        result(&mut command(&p, &hash, &args), 1);
        result(&mut command(&p, &hash, &args), 1);
        assert_eq!(read(p.0.join("calls")), "codex\n");
        let text = record(&p, &hash);
        assert!(text.contains(status), "{text}");
        assert_eq!(text.matches("dispatch=").count(), 1);
        assert!(text.contains("output_sha256=-\n"));
        assert!(text.contains("stop_reason=") && text.ends_with("state=failed\n"));
    }
}

#[test]
fn model_bound_to_the_first_client_must_be_verified_before_the_second() {
    let p = project();
    let mut args = plan();
    args.splice(11..11, ["--model", "product=claude-sonnet-4-6"]);
    let index = args.iter().position(|s| *s == "--preset").unwrap();
    args.splice(index..=index + 1, ["--team", "team.txt"]);
    fs::write(
        p.0.join("team.txt"),
        "product lead claude\narchitect design codex\nengineer e codex\nreviewer r claude",
    )
    .unwrap();
    p.stub(
        "claude",
        r#"printf '%s\n' "$@" > "$HOME/args"; printf %s "$CLAUDE""#,
    );
    let item = ARCHITECT_RESULT.replace("src/a.mjs", "Count distinct names");
    for (i, model) in ["claude-opus-4-6", "claude-sonnet-4-6"]
        .into_iter()
        .enumerate()
    {
        let mut opts = args.clone();
        opts.splice(
            11..11,
            ["--attempt", if i == 0 { "first" } else { "second" }],
        );
        let out = result(
            p.cli()
                .env("FACTORY_USAGE", "structured")
                .arg("preview")
                .args(&opts),
            0,
        );
        let hash = value(&out, "selection_sha256=");
        let mut changed = opts.clone();
        let pos = changed.iter().position(|a| *a == "--model").unwrap();
        changed[pos + 1] = "product=claude-opus-4-6";
        result(
            command(&p, hash, &changed).env("FACTORY_USAGE", "structured"),
            1,
        );
        result(
            command(&p, hash, &opts)
                .env("FACTORY_USAGE", "structured")
                .env("CLAUDE", item.replace("claude-sonnet-4-6", model))
                .env(
                    "CODEX",
                    PRODUCT_EVENTS.replace("Count distinct names", "src/a.mjs"),
                ),
            if i == 0 { 1 } else { 0 },
        );
        assert!(read(p.0.join("args")).contains("--model\nclaude-sonnet-4-6\n"));
        let text = record(&p, hash);
        assert!(text.contains(&format!("reported_model={model}")));
        if i == 0 {
            assert_eq!(read(p.0.join("calls")), "claude\n");
            assert!(text.contains("model_verification=unverified"));
        } else {
            assert_eq!(read(p.0.join("calls")), "claude\nclaude\ncodex\n");
            assert!(text.contains("model_verification=verified"));
        }
    }
}

#[test]
fn unavailable_guidance_cannot_start_a_client_or_change_a_manual_qa_selection() {
    let p = project();
    fs::write(p.0.join("src/catalog.mjs"), "export const x = 1;").unwrap();
    let (dir, hash) = p.prepare("node", "src/catalog.mjs");
    let id = dir.file_name().unwrap().to_str().unwrap();
    let qa = planned("qa", id, &hash);
    let unchanged = preview(&p, &qa);
    let before = read(p.0.join("calls"));
    let key = "a".repeat(64);
    for args in [plan(), qa.clone()] {
        for option in ["--guidance", "--grant"] {
            let mut attempted = args.clone();
            attempted.splice(
                11..11,
                [option, "qa-order", &key, ".factory/missing", "a", "b"],
            );
            let out = result(p.cli().arg("preview").args(&attempted), 1);
            assert!(out.contains("status=incomplete"));
            assert!(!out.contains("selection_sha256="));
            result(&mut command(&p, &unchanged, &attempted), 1);
        }
    }
    assert_eq!(read(p.0.join("calls")), before);
    assert_eq!(preview(&p, &qa), unchanged);
    assert!(!dir.join("review.txt").exists());
    result(
        command(&p, &unchanged, &qa).env(
            "CODEX",
            "ACCEPTANCE\nimport test from 'node:test';\ntest('check',()=>{});",
        ),
        0,
    );
    assert_eq!(read(p.0.join("calls")), format!("{before}codex\n"));
    assert!(!p.0.join(".factory/guidance-qa-order.tsv").exists());
}
