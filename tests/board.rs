use std::{fs, os::unix::fs::symlink, path::PathBuf, process::Command};

const ID: &str = "factory.Example123";
const BASE: &str = "profile=Rust\nengineer=dev codex OpenAI\nreviewer=judge claude Anthropic\nbase_passed=83\nbase_satisfied=false\ndispatch=engineer\n";

struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

impl Project {
    fn new() -> Self {
        let out = Command::new("/usr/bin/mktemp")
            .arg("-d")
            .arg(std::env::temp_dir().join("board.XXXXXXXX"))
            .output()
            .unwrap();
        assert!(out.status.success());
        let project = Self(String::from_utf8(out.stdout).unwrap().trim().into());
        fs::create_dir_all(project.0.join(".factory").join(ID)).unwrap();
        project
    }

    fn report(&self) -> PathBuf {
        self.0.join(".factory").join(ID).join("report.txt")
    }

    fn render(&self, args: &[&str], code: i32) -> String {
        let out = Command::new(env!("CARGO_BIN_EXE_factory"))
            .current_dir(&self.0)
            .env("PATH", "/nonexistent")
            .args(["board", "--project", "."])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code));
        assert!(!String::from_utf8_lossy(&out.stderr).contains("PRIVATE_MARKER"));
        let html = String::from_utf8(out.stdout).unwrap();
        assert!(!html.contains("PRIVATE_MARKER"));
        html
    }
}

#[test]
fn follows_a_selected_run_without_modifying_it() {
    let p = Project::new();
    let args = ["--run", ID];
    assert!(p.render(&args, 0).contains("data-state=\"unknown\""));
    let report = format!("{BASE}file=PRIVATE_MARKER\n");
    fs::write(p.report(), &report).unwrap();
    let html = p.render(&args, 0);
    assert!(html.contains("data-state=\"running\""));
    assert!(html.contains("Engenharia") && html.contains("83"));
    assert_eq!(fs::read_to_string(p.report()).unwrap(), report);
    fs::write(p.report(), format!("{BASE}state=failed\n")).unwrap();
    assert!(p.render(&args, 0).contains("data-state=\"failed\""));
    fs::write(
        p.report(),
        "profile=Node\nbase_passed=3\nbase_satisfied=true\nstate=already_satisfied\n",
    )
    .unwrap();
    let done = p.render(&["--run", ID, "--lang", "en"], 0);
    assert!(done.contains("data-state=\"done\"") && done.contains("Already satisfied"));
}

#[test]
fn follows_single_agent_reports_without_assuming_a_team_review() {
    let p = Project::new();
    let hash = "b".repeat(64);
    let start = format!("task=factory version\nagent=codex\nprovider=OpenAI\nbase_sha256={hash}\n");
    fs::write(p.report(), &start).unwrap();
    assert!(p.render(&[], 0).contains("data-state=\"pending\""));
    let active = format!("{start}base_passed=12\nbase_satisfied=false\nattempt=1\n");
    fs::write(p.report(), &active).unwrap();
    let html = p.render(&[], 0);
    assert!(html.contains("data-state=\"running\"") && html.contains("codex"));
    let review = format!(
        "{active}candidate_passed=13\ncandidate_satisfied=true\ncandidate_sha256={hash}\npatch_sha256={hash}\nelapsed_ms=2000\nstate=review_required\n"
    );
    fs::write(p.report(), &review).unwrap();
    let html = p.render(&["--lang", "en"], 0);
    assert!(html.contains("Human review") && html.contains("Done <span>0</span>"));
    assert!(html.contains("Check evidence <b>1</b>"));
    assert!(html.contains("Manual review only"));
    assert!(!html.contains("before deciding in the CLI") && !html.contains("factory decide"));
    for bad in [
        review.replace("candidate_passed=13", "candidate_passed=12"),
        review.replace("attempt=1\n", ""),
        review.replace("attempt=1", "attempt=2"),
        review.replace("attempt=1", "attempt=1\ndispatch=engineer"),
        review.replace("task=factory version", "task=PRIVATE_MARKER"),
        review.replace("task=factory version", "task=factory version\nprofile=Rust"),
        review.replace("agent=codex", "agent=PRIVATE_MARKER"),
        review.replace("base_satisfied=false", "base_satisfied=true"),
        review.replace("candidate_satisfied=true", "candidate_satisfied=false"),
        review.replace("base_sha256=", "other="),
        review.replace("attempt=1", "dispatch=engineer"),
        review.replace("task=factory version", "profile=Rust"),
    ] {
        fs::write(p.report(), bad).unwrap();
        assert!(p.render(&[], 0).contains("data-state=\"unknown\""));
    }
}

#[test]
fn incomplete_progress_does_not_claim_a_worker_or_a_completed_task() {
    let p = Project::new();
    let start = format!("profile=Node\nbase_sha256={}\n", "a".repeat(64));
    fs::write(
        p.report(),
        format!("{BASE}candidate_passed=83\ncandidate_satisfied=true\ndispatch=reviewer\n"),
    )
    .unwrap();
    let html = p.render(&[], 0);
    assert!(html.contains("data-state=\"running\"") && html.contains("Revisão · claude"));
    for entry in [
        "profile=Rust\n".to_string(),
        "profile=Node\nbase_passed=1\n".to_string(),
        format!("{start}base_passed=1\n"),
        format!("{start}base_satisfied=false\n"),
        format!("{start}dispatch=engineer\n"),
        format!("{start}candidate_passed=2\ncandidate_satisfied=true\n"),
        "profile=Rust\nbase_satisfied=false\ndispatch=engineer\n".to_string(),
        "profile=Rust\nbase_passed=1\nbase_satisfied=true\ndispatch=engineer\n".to_string(),
        "profile=Rust\nbase_passed=1\nbase_satisfied=false\nreview=approved\n".to_string(),
        format!("{BASE}dispatch=PRIVATE_MARKER\n"),
        format!("{BASE}dispatch=qa\npartial\n"),
        format!("{BASE}elapsed_ms=1\n"),
        format!("{BASE}candidate_passed=3\n"),
        format!("{BASE}state=failed\npartial\n"),
        format!("{BASE}state=failed\ndispatch=qa\n"),
        "task=register claude\nbase_passed=2\nbase_satisfied=true\nattempt=1\nstate=already_satisfied\n".to_string(),
        "profile=Node\nbase_passed=2\nbase_satisfied=true\nreview=approved\nstate=already_satisfied\n".to_string(),
    ] {
        fs::write(p.report(), &entry).unwrap();
        assert!(p.render(&[], 0).contains("data-state=\"unknown\""), "{entry}");
    }
}

#[test]
fn partial_reports_never_imply_human_approval() {
    let p = Project::new();
    for data in [
        "",
        "PRIVATE_MARKER\n",
        "state=review_required\n",
        "state=already_satisfied",
        "state=already_satisfied\nstate=failed\n",
        "state=PRIVATE_MARKER\n",
    ] {
        fs::write(p.report(), data).unwrap();
        assert!(
            p.render(&["--run", ID], 0)
                .contains("data-state=\"unknown\"")
        );
    }
}

#[test]
fn reads_only_local_regular_reports() {
    let p = Project::new();
    let other = Project::new();
    fs::write(
        other.report(),
        format!("{BASE}issue=978\nrepository=a/b\nstate=failed\n"),
    )
    .unwrap();
    symlink(other.report(), p.report()).unwrap();
    assert!(
        p.render(&["--run", ID], 0)
            .contains("data-state=\"unknown\"")
    );
    symlink(
        other.report().parent().unwrap(),
        p.0.join(".factory/factory.Example124"),
    )
    .unwrap();
    assert!(!p.render(&[], 0).contains("#978"));
    assert!(
        !p.render(&["--run", "factory.Example124"], 0)
            .contains("#978")
    );
    symlink(&other.0, p.0.join("linked-project")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_factory"))
        .current_dir(&p.0)
        .args(["board", "--project", "linked-project"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    for args in [
        vec!["--run", "../PRIVATE_MARKER"],
        vec!["--run", ID, "--lang", "fr"],
        vec!["--run", ID, "--approve", "PRIVATE_MARKER"],
    ] {
        assert!(p.render(&args, 2).is_empty());
    }
}

#[test]
fn groups_attempts_only_when_issue_and_repository_match() {
    let p = Project::new();
    assert!(p.render(&[], 0).contains("data-state=\"unknown\""));
    let repo = "repository=PRIVATE_MARKER/tool\nissue=42\n";
    let first = format!("{BASE}{repo}state=failed\n");
    fs::write(p.report(), &first).unwrap();
    let reports = p.0.join(".factory");
    for (name, entry) in [
        ("factory.Example124", format!("{BASE}{repo}state=failed\n")),
        ("factory.Example125", first.replace("/tool", "/another")),
        ("factory.Example126", BASE.to_owned()),
        ("factory.Example127", BASE.to_owned()),
        ("PRIVATE_MARKER", first),
    ] {
        let run = reports.join(name);
        fs::create_dir(&run).unwrap();
        fs::write(run.join("report.txt"), entry).unwrap();
    }
    let html = p.render(&[], 0);
    assert_eq!(html.matches("data-state=\"").count(), 4);
    assert_eq!(html.matches("data-attempts=\"2\"").count(), 1);
    assert!(html.contains("#42"));
    let selected = p.render(&["--run", ID], 0);
    assert!(!selected.contains("factory.Example124"));
    assert_eq!(selected.matches("data-state=\"").count(), 1);
}

#[test]
fn groups_case_variants_but_keeps_invalid_repository_names_separate() {
    let p = Project::new();
    let runs = p.0.join(".factory");
    for (i, repo) in ["Team/Tool", "team/tool", "../tool", "../tool"]
        .iter()
        .enumerate()
    {
        let run = runs.join(format!("factory.Example12{i}"));
        fs::create_dir_all(&run).unwrap();
        fs::write(
            run.join("report.txt"),
            format!("{BASE}repository={repo}\nissue=4\n"),
        )
        .unwrap();
    }
    let html = p.render(&[], 0);
    assert_eq!(html.matches("data-state=\"").count(), 3);
    assert_eq!(html.matches("data-attempts=\"2\"").count(), 1);
    assert_eq!(html.matches("<strong>Tarefa #4</strong>").count(), 1);
}

#[test]
fn displays_review_only_with_evidence_and_recovers_on_refresh() {
    let p = Project::new();
    let hash = "a".repeat(64);
    let report = format!(
        "{BASE}acceptance_sha256={hash}\ncandidate_passed=83\ncandidate_satisfied=true\ndispatch=reviewer\nreview=approved\ncandidate_sha256={hash}\npatch_sha256={hash}\nelapsed_ms=100934\nstate=review_required\n"
    );
    for invalid in [
        report.replace("83\ncandidate_satisfied", "82\ncandidate_satisfied"),
        report.replace("review=approved", "review=not_approved"),
        report.replace("candidate_sha256", "PRIVATE_MARKER"),
        report.replace("patch_sha256", "PRIVATE_MARKER"),
        report.replace(&format!("patch_sha256={hash}"), "patch_sha256=abc"),
        report.replace(
            &format!("patch_sha256={hash}"),
            &format!("patch_sha256={}", "x".repeat(64)),
        ),
        report.trim_end().to_owned(),
    ] {
        fs::write(p.report(), invalid).unwrap();
        assert!(p.render(&[], 0).contains("data-state=\"unknown\""));
    }
    fs::write(p.report(), report).unwrap();
    let html = p.render(&[], 0);
    assert!(html.contains("data-state=\"review\"") && html.contains("1m 40s"));
    assert!(html.contains("Revisão humana") && html.contains("Por avaliar"));
    assert!(html.contains("Apenas revisão manual") && html.contains("Decisões pendentes <b>0</b>"));
    assert!(html.contains("Revisão · claude"));
    assert!(html.contains("Mutator") && html.contains("Dryer") && html.contains("Crapper"));
    assert!(html.contains("default-src 'none'") && !html.contains("https://"));
}

#[test]
fn acceptance_identifies_the_checked_version_and_the_pending_step() {
    let p = Project::new();
    let start = format!("profile=Node\nbase_sha256={}\n", "a".repeat(64));
    fs::write(p.report(), &start).unwrap();
    let waiting = p.render(&[], 0);
    assert!(waiting.contains("Aguarda a primeira verificação."));
    assert!(waiting.contains("<dt>Teste de aceitação</dt><dd>Sem resultado</dd>"));

    fs::write(
        p.report(),
        format!("{start}base_passed=18\nbase_satisfied=false\n"),
    )
    .unwrap();
    let pending = p.render(&[], 0);
    assert!(pending.contains("<dt>Teste de aceitação na base</dt><dd>Falhou</dd>"));
    assert!(pending.contains("O teste falhou na base. Aguarda o início do trabalho."));
    assert!(!pending.contains("Aguarda a primeira verificação."));
    let english = p.render(&["--run", ID, "--lang", "en"], 0);
    assert!(english.contains("<dt>Baseline acceptance test</dt><dd>Failed</dd>"));
    assert!(english.contains("The baseline failed the test. Wait for work to start."));
    assert!(!english.contains("Wait for the first check."));

    fs::write(
        p.report(),
        format!("{BASE}candidate_passed=84\ncandidate_satisfied=true\n"),
    )
    .unwrap();
    assert!(
        p.render(&[], 0)
            .contains("<dt>Teste de aceitação na proposta</dt><dd>Passou</dd>")
    );
    assert!(
        p.render(&["--lang", "en"], 0)
            .contains("<dt>Proposal acceptance test</dt><dd>Passed</dd>")
    );
    fs::write(
        p.report(),
        format!("{BASE}candidate_passed=83\ncandidate_satisfied=false\nstate=failed\n"),
    )
    .unwrap();
    let failed = p.render(&[], 0);
    assert!(failed.contains("<dt>Teste de aceitação na proposta</dt><dd>Falhou</dd>"));
    assert!(failed.contains("Confirma o último passo antes de repetir a tarefa."));
}

#[test]
fn acceptance_does_not_attribute_missing_or_untrusted_results() {
    let p = Project::new();
    for report in [
        "profile=Node\nbase_satisfied=false\nstate=failed\n".to_owned(),
        format!("{BASE}candidate_passed=83\nstate=failed\n"),
        format!("{BASE}candidate_passed=83\ncandidate_satisfied=true\nstate=unrecognized\n"),
    ] {
        fs::write(p.report(), report).unwrap();
        let html = p.render(&[], 0);
        assert!(html.contains("<dt>Teste de aceitação</dt><dd>Sem resultado</dd>"));
        assert!(!html.contains("<dd>Falhou</dd>") && !html.contains("<dd>Passou</dd>"));
    }
}

#[test]
fn english_summary_agrees_with_the_attention_count() {
    let p = Project::new();
    let summary = || p.render(&["--lang", "en"], 0);
    for id in [ID, metrics::SECOND] {
        metrics::write(&p, id, "report.txt", BASE);
    }
    assert!(summary().contains("2 on the board · 0 need attention"));
    let failed = format!("{BASE}state=failed\n");
    metrics::write(&p, ID, "report.txt", &failed);
    assert!(summary().contains("2 on the board · 1 needs attention"));
    metrics::write(&p, metrics::SECOND, "report.txt", &failed);
    assert!(summary().contains("2 on the board · 2 need attention"));
}

#[test]
fn respects_the_selected_language_and_four_columns() {
    let p = Project::new();
    let pending = "profile=Rust\nbase_passed=1\nbase_satisfied=false\n";
    fs::write(p.report(), pending).unwrap();
    let html = p.render(&["--lang", "pt"], 0);
    assert!(html.contains("lang=\"pt-PT\"") && html.contains("data-watch=\"false\""));
    assert!(html.contains("Por fazer <span>1</span>"));
    assert!(html.contains("data-state=\"pending\"") && html.contains("<dd>Falhou</dd>"));
    assert!(html.contains("0 a pedir atenção"));
    fs::write(p.report(),format!("{BASE}dispatch=product\ndispatch=architect\ndispatch=qa\ndispatch=security\ndispatch=reviewer\ndispatch=release\n")).unwrap();
    let html = p.render(&["--lang", "en"], 0);
    assert!(html.contains("In progress <span>1</span>"));
    assert!(
        html.contains("Engineering → Product → Architecture → QA → Security → Review → Release")
    );
    fs::write(p.report(), format!("{BASE}elapsed_ms=999\nstate=failed\n")).unwrap();
    let html = p.render(&[], 0);
    assert!(html.contains("999 ms") && html.contains("1 a pedir atenção"));
    fs::write(p.report(), "task=factory version\nbase_passed=1\nbase_satisfied=true\nelapsed_ms=1000\nstate=already_satisfied\n").unwrap();
    let html = p.render(&[], 0);
    assert!(html.contains("Concluído <span>1</span>"));
    assert!(html.contains("1s") && html.contains("<dd>Passou</dd>"));
    for args in [
        vec!["--invalid", "pt"],
        vec!["--language", "en"],
        vec!["--lang", "de"],
        vec!["--watch", "--watch"],
        vec!["--run", "factory.A!BCDEFGHI"],
        vec!["--run", "factory.short"],
    ] {
        assert!(p.render(&args, 2).is_empty());
    }
}

#[test]
fn specialist_decisions_require_a_matching_dispatch() {
    let p = Project::new();
    let done = "profile=Node\nbase_passed=1\nbase_satisfied=true\n";
    for report in [
        format!("{done}security_decision=not_approved\nstate=already_satisfied\n"),
        format!("{done}qa_decision=approved\nstate=already_satisfied\n"),
        format!("{BASE}product_decision=approved\n"),
    ] {
        fs::write(p.report(), report).unwrap();
        assert!(p.render(&[], 0).contains("data-state=\"unknown\""));
    }

    let active = BASE.replace(
        "dispatch=engineer",
        "dispatch=product\nproduct_decision=approved\ndispatch=engineer",
    );
    fs::write(p.report(), active).unwrap();
    assert!(p.render(&[], 0).contains("data-state=\"running\""));
}

#[test]
fn no_completion_from_contradictory_evidence_or_stale_work() {
    let p = Project::new();
    for invalid in [
        "profile=Node\nbase_passed=1\nbase_satisfied=true\ndispatch=engineer\nstate=already_satisfied\n",
        "profile=Rust\nbase_passed=1\nbase_satisfied=true\ncandidate_passed=1\nstate=already_satisfied\n",
        "profile=Rust\nbase_passed=1\nbase_satisfied=false\nstate=already_satisfied\n",
        "profile=Rust\nbase_passed=0\nbase_satisfied=true\nstate=already_satisfied\n",
        "profile=Rust\nstate=unrecognized\n",
        "profile=Rust\nstate=failed\nstate=failed\n",
    ] {
        fs::write(p.report(), invalid).unwrap();
        assert!(p.render(&[], 0).contains("data-state=\"unknown\""));
    }
    fs::write(p.report(), BASE).unwrap();
    fs::File::open(p.report())
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(300))
        .unwrap();
    assert!(p.render(&[], 0).contains("data-state=\"unknown\""));
}

#[test]
fn rejects_unknown_project_flags_and_missing_directories() {
    let p = Project::new();
    for args in [["--folder", "."], ["--project", "PRIVATE_MARKER"]] {
        let out = Command::new(env!("CARGO_BIN_EXE_factory"))
            .current_dir(&p.0)
            .arg("board")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&out.stderr).contains("PRIVATE_MARKER"));
    }
}

#[test]
fn reports_an_unavailable_watch_directory_in_both_languages() {
    let p = Project::new();
    for (lang, message) in [("pt", "Quadro indisponível"), ("en", "Board unavailable")] {
        let out = Command::new(env!("CARGO_BIN_EXE_factory"))
            .current_dir(&p.0)
            .env("TMPDIR", p.0.join("PRIVATE_MARKER"))
            .args(["board", "--project", ".", "--lang", lang, "--watch"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1));
        assert_eq!(String::from_utf8(out.stderr).unwrap().trim(), message);
    }
}

#[test]
fn skips_links_and_applies_the_report_size_limit() {
    let p = Project::new();
    let root = p.0.join(".factory");
    let end = "\nstate=failed\n";
    let at_limit = format!(
        "{BASE}file={}{}",
        "x".repeat(65536 - BASE.len() - 5 - end.len()),
        end
    );
    fs::write(p.report(), &at_limit).unwrap();
    assert!(p.render(&[], 0).contains("data-state=\"failed\""));
    fs::write(p.report(), format!("x{at_limit}")).unwrap();
    assert!(p.render(&[], 0).contains("data-state=\"unknown\""));
    fs::write(p.report(), format!("{BASE}state=failed\n")).unwrap();
    fs::hard_link(p.report(), p.0.join("external")).unwrap();
    assert!(p.render(&[], 0).contains("data-state=\"unknown\""));
    symlink(root.join(ID), root.join("factory.Example125")).unwrap();
    fs::write(root.join("factory.Example126"), BASE).unwrap();
    assert_eq!(p.render(&[], 0).matches("data-state=\"").count(), 1);
    fs::rename(&root, p.0.join("outside")).unwrap();
    symlink(p.0.join("outside"), root).unwrap();
    assert!(!p.render(&[], 0).contains(ID));
}

#[test]
fn watch_publishes_changes_privately_and_stops_on_enter() {
    use std::{
        io::{BufRead, BufReader, Write},
        process::Stdio,
        time::{Duration, Instant},
    };
    let workspace = Project::new();
    fs::write(workspace.report(), BASE).unwrap();
    let project = workspace.0.join("selected");
    fs::create_dir(&project).unwrap();
    fs::rename(workspace.0.join(".factory"), project.join(".factory")).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_factory"))
        .current_dir(&workspace.0)
        .args(["board", "--project", "selected", "--watch"])
        .env("TMPDIR", &workspace.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let pipe = child.stdout.take().unwrap();
    let (writer, reader) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        BufReader::new(pipe).read_line(&mut line).unwrap();
        let _ = writer.send(line);
    });
    let line = reader.recv_timeout(Duration::from_secs(5)).unwrap();
    let page = PathBuf::from(line.trim());
    let initial = fs::read_to_string(&page).unwrap();
    assert!(initial.contains("data-watch=\"true\"") && initial.contains("data-state=\"running\""));
    let wait_for = |expected: &str| {
        let deadline = Instant::now() + Duration::from_secs(8);
        while !fs::read_to_string(&page).unwrap().contains(expected) {
            assert!(Instant::now() < deadline, "Expected {expected}");
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    fs::write(
        project.join(".factory").join(ID).join("report.txt"),
        format!("{BASE}state=failed\n"),
    )
    .unwrap();
    wait_for("data-state=\"failed\"");
    fs::write(
        project.join(".factory").join(ID).join("report.txt"),
        format!("task=factory version\nagent=codex\nprovider=OpenAI\nbase_sha256={}\nbase_passed=5\nbase_satisfied=true\nautomatic_feedback=already_satisfied\nstate=already_satisfied\n", "a".repeat(64)),
    )
    .unwrap();
    wait_for("data-verified=\"1\"");
    let updated = fs::read_to_string(&page).unwrap();
    assert!(updated.contains("data-signal=\"already_satisfied\""));
    assert!(updated.contains("Atualização em pausa"));
    fs::rename(&project, workspace.0.join("old")).unwrap();
    symlink(workspace.0.join("old"), &project).unwrap();
    wait_for("Sem registos disponíveis");
    child.stdin.take().unwrap().write_all(b"\n").unwrap();
    assert!(child.wait().unwrap().success());
    assert!(!page.exists());
}

#[test]
fn quality_summaries_only_show_bound_numeric_evidence() {
    let p = Project::new();
    let hash = "a".repeat(64);
    let report = format!(
        "{BASE}base_sha256={hash}\nacceptance_sha256={hash}\ncandidate_sha256={hash}\ncandidate_passed=83\ncandidate_satisfied=true\ndispatch=reviewer\nreview=approved\npatch_sha256={hash}\nquality_candidate_sha256={hash}\nquality_test_sha256={hash}\nquality_base_sha256={hash}\nquality_functions=3\nquality_coverage=98.5\nquality_crap_max=8.5\nquality_duplicates=1\nquality_executed=4\nquality_killed=3\nquality_survived=1\nquality_uncovered=2\nquality=review\nstate=review_required\n"
    );
    fs::write(p.report(), &report).unwrap();
    let html = p.render(&[], 0);
    for marker in [
        "98.5%",
        "CRAP 8.5",
        "Detetadas 3",
        "Sobreviventes 1",
        "Sem cobertura 2",
    ] {
        assert!(html.contains(marker), "{marker}");
    }
    for bad in [
        report.replace("quality_test_sha256=", "quality_test_sha256=b"),
        report.replace("quality=review", "quality=passed"),
        report.replace("quality_survived=1", "quality_survived=PRIVATE_MARKER"),
        report.replace("quality_executed=4", "quality_executed=3"),
        report.replace("profile=Rust", "profile=Node"),
    ] {
        fs::write(p.report(), bad).unwrap();
        let html = p.render(&["--lang", "en"], 0);
        assert!(html.contains("Not assessed") && !html.contains("98.5%"));
    }
}

#[path = "board/metrics.rs"]
mod metrics;

#[path = "board/efficiency.rs"]
mod efficiency;

#[path = "board/history.rs"]
mod history;

#[test]
fn local_reviews_show_only_an_unambiguous_safe_reference() {
    let p = Project::new();
    let hash = "b".repeat(64);
    let local = format!(
        "local_task=local:81\nproject_sha256={hash}\ntask_sha256={hash}\ntask_review_sha256={hash}\nrevision={}\nfile=src/a.mjs\nbase_sha256={hash}\n{BASE}acceptance_sha256={hash}\ncandidate_passed=83\ncandidate_satisfied=true\ndispatch=reviewer\nreview=approved\ncandidate_sha256={hash}\npatch_sha256={hash}\nelapsed_ms=12\nstate=review_required\n",
        "c".repeat(40)
    );
    fs::write(p.report(), &local).unwrap();
    assert!(p.render(&[], 0).contains("Local · 81 · bbbbbbbbbbbb"));
    for altered in [
        local.replace("local:81", "local:<PRIVATE_MARKER>"),
        local.replace("local:81", "local:../81"),
        local.replace("local:81", "local:81\nlocal_task=local:82"),
        local.replace("task_review_sha256=", "missing="),
        local.replace("task_sha256=", "task_sha256=<PRIVATE_MARKER>"),
        local.replace("revision=", "revision=f"),
        local.replace("revision=c", "revision=z"),
        format!("branch=main\n{local}"),
        format!("goal_sha256={hash}\n{local}"),
        format!("issue=81\nrepository=team/tool\n{local}"),
        format!("task=factory version\n{local}"),
    ] {
        fs::write(p.report(), altered).unwrap();
        let html = p.render(&["--lang", "en"], 0);
        assert!(!html.contains("factory decide") && !html.contains("Local · 81"));
        assert!(!html.contains("Task #81"));
    }
}
