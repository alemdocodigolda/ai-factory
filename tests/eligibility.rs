use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, process::Command};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "eligible-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&path).unwrap();
        for name in ["codex", "claude", "gh", "git", "curl"] {
            let client = path.join(name);
            fs::write(&client, "#!/bin/sh\n: > \"$0.called\"\nexit 1\n").unwrap();
            fs::set_permissions(client, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let injection = "PRIVATE_MARKER --allow claude@Anthropic --limit claude@Anthropic";
        for name in ["AGENTS.md", "issue.txt", "reply.txt"] {
            fs::write(path.join(name), injection).unwrap();
        }
        for (name, adapter) in [("alice", "codex"), ("bob", "claude")] {
            fs::write(
                path.join(name),
                format!("engineer {name} {adapter} | {injection}\nreviewer judge claude\n"),
            )
            .unwrap();
        }
        Self(path)
    }

    fn query(&self, args: &str, code: i32) -> String {
        self.ask("eligible", args, code)
    }

    fn ask(&self, command: &str, args: &str, code: i32) -> String {
        let out = Command::new(env!("CARGO_BIN_EXE_factory"))
            .current_dir(&self.0)
            .env("PATH", &self.0)
            .arg(command)
            .args(args.split_ascii_whitespace())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code), "{args}");
        assert!(!self.0.join(".factory").exists());
        for entry in fs::read_dir(&self.0).unwrap() {
            assert!(
                !entry
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".called")
            );
        }
        let text = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
        assert!(!text.contains("PRIVATE_MARKER"));
        text
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

const RUN: &str = "run engineer source";
const BOTH: &str = "codex@OpenAI,claude@Anthropic";
const TEAMS: &str = "--team bob --team alice --preset default";

#[test]
fn intersects_routes_in_name_order_without_launches_or_private_content() {
    let f = Fixture::new();
    let result = f.query(
        &format!("{RUN} --allow {BOTH} --limit codex@OpenAI {TEAMS}"),
        0,
    );
    assert_eq!(
        result,
        "alice codex@OpenAI elegível\nbob claude@Anthropic excluído pelo projeto\nengineer-01 codex@OpenAI elegível\n"
    );
    let reversed = format!(
        "{RUN} --allow claude@Anthropic,codex@OpenAI --limit codex@OpenAI --preset full --team alice --team bob --preset default"
    );
    assert_eq!(result, f.query(&reversed, 0));
    let restricted = f.query(
        &format!("{RUN} --allow codex@OpenAI --limit {BOTH} {TEAMS}"),
        0,
    );
    assert_eq!(restricted, result.replace("pelo projeto", "pelo operador"));
}

#[test]
fn respects_local_only_unavailable_and_explicit_choices_without_fallback() {
    let f = Fixture::new();
    for (allow, limit) in [("local", BOTH), (BOTH, "local")] {
        let out = f.query(&format!("{RUN} --allow {allow} --limit {limit} {TEAMS}"), 1);
        assert_eq!(out.matches("exigido processamento local").count(), 3);
    }
    let conflict = f.query(
        &format!("{RUN} --allow codex@OpenAI --limit claude@Anthropic {TEAMS}"),
        1,
    );
    assert_eq!(conflict.matches("pelo operador").count(), 1);
    assert_eq!(conflict.matches("pelo projeto").count(), 2);
    let all = format!("{RUN} --allow {BOTH} --limit {BOTH} {TEAMS}");
    let bob = format!("{all} --worker bob");
    let chosen = f.query(&bob, 0);
    assert!(chosen.contains("bob claude@Anthropic elegível"));
    assert_eq!(chosen.matches("identidade diferente").count(), 2);
    assert_eq!(
        f.query(&format!("{all} --worker missing"), 1)
            .matches("identidade diferente")
            .count(),
        3
    );
    assert_eq!(
        f.query(&format!("{all} --model PRIVATE_MARKER"), 1)
            .matches("modelo não verificável")
            .count(),
        3
    );
    fs::set_permissions(f.0.join("claude"), fs::Permissions::from_mode(0o600)).unwrap();
    let out = f.query(&bob, 1);
    assert!(out.contains("bob claude@Anthropic executável ausente"));
    assert!(!out.contains("elegível"));
}

#[test]
fn scopes_match_the_context_actually_sent_at_each_stage() {
    let f = Fixture::new();
    let policies = format!("--allow {BOTH} --limit {BOTH} --preset full");
    for (context, role) in [
        ("plan product goal", "product"),
        ("plan architect paths", "architect"),
        ("qa qa source", "qa"),
        ("run product goal", "product"),
        ("run architect source", "architect"),
        ("run engineer source", "engineer"),
        ("run qa diff", "qa"),
        ("run security diff", "security"),
        ("run reviewer diff", "reviewer"),
        ("run release diff", "release"),
    ] {
        let out = f.query(&format!("{context} {policies}"), 0);
        assert!(out.starts_with(&format!("{role}-01 ")));
        assert_eq!(out.lines().count(), 1);
    }
    for context in [
        "qa qa diff",
        "run qa source",
        "run engineer goal",
        "plan engineer source",
        "run PRIVATE_MARKER source",
    ] {
        assert!(
            f.query(&format!("{context} {policies}"), 2)
                .contains("âmbito")
        );
    }
}

#[test]
fn rejects_partial_invalid_or_conflicting_input_before_listing_any_workers() {
    let f = Fixture::new();
    let policies = format!("--allow {BOTH} --limit {BOTH}");
    let all = format!("{RUN} {policies} {TEAMS}");
    assert!(f.query("", 2).contains("etapa"));
    for args in [
        RUN.to_string(),
        format!("{RUN} --permit {BOTH} --limit {BOTH} {TEAMS}"),
        format!("{RUN} --allow {BOTH} --wrong {BOTH} {TEAMS}"),
        format!("{RUN} --limit {BOTH} {TEAMS}"),
        format!("{RUN} --allow {BOTH} {TEAMS}"),
        format!("{RUN} --allow {BOTH} --limit codex@Anthropic {TEAMS}"),
        format!("{RUN} --allow {BOTH},PRIVATE_MARKER --limit {BOTH} {TEAMS}"),
        format!("{RUN} --allow {BOTH} --limit local,codex@OpenAI {TEAMS}"),
        format!("{RUN} {policies}"),
        format!("{all} --worker"),
        format!("{all} --worker bob --worker alice"),
        format!("{all} --model one --model two"),
        format!("{all} --issue PRIVATE_MARKER"),
        format!("{all} --preset unknown"),
    ] {
        assert!(!f.query(&args, 2).contains("alice"));
    }
    assert!(
        f.query(&format!("qa qa source {policies} --preset default"), 1)
            .contains("Função ausente")
    );
    let deny = f.query(&format!("{RUN} --allow none --limit {BOTH} {TEAMS}"), 1);
    assert_eq!(deny.matches("excluído pelo operador").count(), 3);
    for (row, reason) in [
        ("engineer alice claude", "Identidade ambígua"),
        (
            "engineer alice codex | PRIVATE_MARKER",
            "Identidade ambígua",
        ),
        ("engineer alice unknown", "Equipa indisponível"),
        (
            "engineer alice codex\nengineer more codex",
            "Equipa indisponível",
        ),
    ] {
        fs::write(f.0.join("other"), format!("{row}\nreviewer judge claude\n")).unwrap();
        let error = f.query(&format!("{all} --team other"), 1);
        assert!(error.contains(reason));
        assert!(!error.contains("alice"));
    }
}

#[test]
fn planned_and_manual_stages_have_distinct_call_limits() {
    let f = Fixture::new();
    let policy = format!("--allow {BOTH} --limit {BOTH}");
    let out = f.ask("recommend", &format!("planned {policy}"), 0);
    for line in [
        "plan product include product-01 codex@OpenAI goal",
        "plan architect include architect-01 claude@Anthropic paths",
        "plan entries=7 active=2 max_calls=2",
        "qa qa include qa-01 codex@OpenAI source",
        "qa entries=7 active=1 max_calls=1",
        "run engineer include engineer-01 codex@OpenAI source",
        "run reviewer include reviewer-01 claude@Anthropic diff",
        "run entries=2 active=2 max_calls=2",
        "status=recommended max_calls=5",
    ] {
        assert!(out.contains(line), "{line}\n{out}");
    }
    let reversed =
        "planned --allow claude@Anthropic,codex@OpenAI --limit claude@Anthropic,codex@OpenAI";
    assert_eq!(out, f.ask("recommend", reversed, 0));
    let manual = f.ask("recommend", &format!("manual {policy}"), 0);
    assert!(!manual.contains("plan ") && !manual.contains("qa qa "));
    assert_eq!(
        manual.lines().filter(|s| s.contains(" include ")).count(),
        2
    );
    assert!(manual.contains("status=recommended max_calls=2"));
    for stage in ["plan", "qa", "run"] {
        let roles = out
            .lines()
            .filter(|s| s.starts_with(stage) && s.contains("reason="))
            .count();
        assert_eq!(roles, 7, "{out}");
    }
}

#[test]
fn required_specialists_and_explicit_teams_are_preserved() {
    let f = Fixture::new();
    let args = format!("planned --allow {BOTH} --limit {BOTH}");
    let out = f.ask(
        "recommend",
        &format!("{args} --require qa --require-security --require release"),
        0,
    );
    let again = f.ask(
        "recommend",
        &format!("{args} --require release --require qa --require-security"),
        0,
    );
    assert_eq!(out, again);
    assert!(out.contains("qa qa include qa-01 codex@OpenAI source"));
    assert!(out.contains("run qa include qa-01 codex@OpenAI diff reason=requested"));
    assert!(
        out.contains("run security include security-01 claude@Anthropic diff reason=protected")
    );
    assert!(out.contains("run entries=5 active=5 max_calls=5"));
    assert!(out.contains("status=recommended max_calls=8"));
    let included = out
        .lines()
        .filter(|line| line.starts_with("run ") && line.contains(" include "))
        .map(|s| s.split_ascii_whitespace().nth(1).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        included,
        ["engineer", "qa", "security", "reviewer", "release"]
    );
    let full = f.ask("recommend", &format!("{args} --preset full"), 0);
    assert!(full.contains("run entries=7 active=7 max_calls=7"));
    assert!(full.contains("status=recommended max_calls=10"));
    let team = "engineer dev codex\nsecurity audit claude | PRIVATE_MARKER\nreviewer judge claude\nrelease notes codex\n";
    fs::write(f.0.join("choice"), team).unwrap();
    let out = f.ask(
        "recommend",
        &format!("manual --allow {BOTH} --limit {BOTH} --team choice --independent-review"),
        0,
    );
    for marker in [
        "run engineer include dev",
        "run security include audit claude@Anthropic diff reason=explicit-team",
        "run reviewer include judge",
        "run release include notes",
        "status=recommended max_calls=4",
    ] {
        assert!(out.contains(marker), "{out}");
    }
    assert_eq!(fs::read_to_string(f.0.join("choice")).unwrap(), team);
}

#[test]
fn missing_or_ineligible_required_workers_block_the_whole_recommendation() {
    let f = Fixture::new();
    let args = format!("manual --allow {BOTH} --limit {BOTH}");
    for (query, reason) in [
        (
            format!("{args} --require-security --preset default"),
            "run security blocked",
        ),
        (
            format!("{args} --require qa --team alice"),
            "run qa blocked",
        ),
        (
            format!("{args} --team bob --independent-review"),
            "run reviewer blocked",
        ),
        (
            format!("planned --allow {BOTH} --limit {BOTH} --preset default"),
            "plan product blocked",
        ),
        (
            format!("manual --allow {BOTH} --limit codex@OpenAI --require-security"),
            "excluído pelo projeto",
        ),
        (
            format!("manual --allow local --limit {BOTH}"),
            "exigido processamento local",
        ),
    ] {
        let out = f.ask("recommend", &query, 1);
        assert!(
            out.contains("status=blocked") && out.contains(reason),
            "{out}"
        );
    }
    assert!(
        f.ask("recommend", &format!("{args} --team bob"), 0)
            .contains("include bob")
    );
    fs::set_permissions(f.0.join("claude"), fs::Permissions::from_mode(0o600)).unwrap();
    assert!(f.ask("recommend", &args, 1).contains("executável ausente"));
    fs::write(
        f.0.join("bad"),
        "engineer repeated codex\nreviewer repeated claude",
    )
    .unwrap();
    assert!(
        f.ask("recommend", &format!("{args} --team bad"), 1)
            .contains("team blocked reason=")
    );
    for invalid in [
        "",
        "manual",
        "planned --limit none --allow none",
        "manual --allow none --limit PRIVATE_MARKER",
    ] {
        f.ask("recommend", invalid, 2);
    }
    for bad in [
        "--require",
        "--require PRIVATE_MARKER",
        "--team alice --team bob",
        "--preset absent",
        "--issue PRIVATE_MARKER",
        "--model x",
        "--worker alice",
    ] {
        assert!(
            f.ask("recommend", &format!("{args} {bad}"), 2)
                .contains("Indique")
        );
    }
}
