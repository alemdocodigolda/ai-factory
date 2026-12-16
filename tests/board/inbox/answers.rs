use super::*;
use std::os::unix::fs::PermissionsExt;
#[path = "../../support/live.rs"]
mod live;
use live::Live;

const OPTIONS: &str = "Incluir clientes inativos?\tSó ativos\tAtivos & inativos";

fn open(p: &Project, lang: &str) -> Live {
    Live::start(
        std::process::Command::new(env!("CARGO_BIN_EXE_factory"))
            .current_dir(&p.0)
            .env("PATH", "/nonexistent"),
        lang,
    )
}

fn prepare(p: &Project) -> std::path::PathBuf {
    let sha = plan(p, ASK, 3, 1);
    question(p, &sha, OPTIONS)
}

fn command(live: &Live, choice: &str) -> String {
    let prefix = format!("data-review=\"{ASK} {choice} ");
    let html = live.page();
    let proof = html
        .split_once(&prefix)
        .expect("missing answer choice")
        .1
        .split_once('"')
        .unwrap()
        .0;
    assert_eq!(proof.len(), 64);
    format!("{ASK} {choice} {proof}")
}

#[test]
fn answers_clear_only_the_reviewed_question_and_reopen_scope_without_dispatch() {
    for (lang, choice, label) in [
        ("pt", "answer-a", "Só ativos"),
        ("en", "answer-b", "Ativos &amp; inativos"),
    ] {
        let p = Project::new();
        let questions = prepare(&p);
        let before = fs::read(&questions).unwrap();
        plan(&p, SCOPE, 1, 10);
        let dir = p.0.join(".factory").join(ASK);
        let file = dir.join("answer.tsv");
        let body = fs::read(dir.join("plan.txt")).unwrap();
        let view = open(&p, lang);
        let first = command(&view, choice);
        let other = command(
            &view,
            if choice == "answer-a" {
                "answer-b"
            } else {
                "answer-a"
            },
        );
        let page = view.page();
        assert_eq!(page.matches(r#"data-gate="question""#).count(), 1);
        assert!(page.contains(label) && !page.contains("PRIVATE_MARKER"));
        assert!(!file.exists());
        assert!(view.confirm(&first).starts_with("HTTP/1.1 204 "));
        let saved = fs::read(&file).unwrap();
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        assert!(view.confirm(&other).starts_with("HTTP/1.1 409 "));
        assert!(view.confirm(&first).starts_with("HTTP/1.1 409 "));
        let after = view.page();
        assert!(!after.contains("data-gate=\"question\""));
        assert_eq!(after.matches("data-gate=\"scope\"").count(), 2);
        let snapshot = p.render(&["--lang", lang], 0);
        assert!(snapshot.contains(label) && snapshot.contains("Incluir clientes inativos?"));
        assert!(snapshot.contains(if lang == "pt" {
            "Resposta local"
        } else {
            "Local answer"
        }));
        assert!(snapshot.contains(if lang == "pt" {
            "Rever o âmbito do plano"
        } else {
            "Review plan scope"
        }));
        assert_eq!(saved, fs::read(&file).unwrap());
        assert_eq!(before, fs::read(questions).unwrap());
        assert_eq!(body, fs::read(dir.join("plan.txt")).unwrap());
        assert!(!dir.join("decision.txt").exists());
    }
}

#[test]
fn answers_reject_stale_options_changes_and_invalid_records() {
    let p = Project::new();
    let file = prepare(&p);
    let initial = fs::read_to_string(&file).unwrap();
    let live = open(&p, "pt");
    let submit = command(&live, "answer-a");
    let record = p.0.join(".factory").join(ASK).join("answer.tsv");
    let reject = |cmd: &str| assert!(live.confirm(cmd).starts_with("HTTP/1.1 409 "));
    reject(&submit.replace("answer-a", "answer-b"));
    reject(&submit.replace("answer-a", "answer-c"));
    reject(&submit.replace(ASK, SCOPE));
    for text in [
        initial.replace("Só ativos", "Somente ativos"),
        initial.replace("inativos?", "arquivados?"),
        initial.replace("Só ativos", "Ativos & inativos"),
        initial.replace("Só ativos", "<b>PRIVATE_MARKER</b>"),
        initial.replace(OPTIONS, "Rever?"),
        initial.replace(OPTIONS, "Um?\tSim"),
        initial.replace(OPTIONS, "Um?\tSim\tNão\tOutra"),
        format!("{initial}{}\n", initial.lines().nth(1).unwrap()),
    ] {
        fs::write(&file, text).unwrap();
        reject(&submit);
        assert!(!live.page().contains("PRIVATE_MARKER"));
        assert!(!record.exists());
    }
    fs::write(&file, initial).unwrap();
    let plan = record.with_file_name("plan.txt");
    let body = fs::read_to_string(&plan).unwrap();
    fs::write(&plan, body.replace("file=src/main", "file=src/other")).unwrap();
    reject(&submit);
    fs::write(&plan, body).unwrap();
    fs::write(&record, "PRIVATE_MARKER\n").unwrap();
    reject(&submit);
    assert!(!live.page().contains("PRIVATE_MARKER"));
    assert_eq!(fs::read_to_string(record).unwrap(), "PRIVATE_MARKER\n");
}

#[test]
fn answers_cannot_be_copied_between_projects_or_carried_over_to_a_new_plan() {
    let p = Project::new();
    let other = Project::new();
    prepare(&p);
    prepare(&other);
    let live = open(&p, "en");
    let foreign = open(&other, "en");
    let action = command(&live, "answer-b");
    assert!(foreign.confirm(&action).starts_with("HTTP/1.1 409 "));
    assert!(live.confirm(&action).starts_with("HTTP/1.1 204 "));
    let path = |project: &Project| project.0.join(".factory").join(ASK).join("answer.tsv");
    fs::copy(path(&p), path(&other)).unwrap();
    assert!(!foreign.page().contains("Local answer"));
    assert!(foreign.confirm(&action).starts_with("HTTP/1.1 409 "));
    plan(&other, SCOPE, 3, 10);
    assert!(!foreign.page().contains("data-gate=\"question\""));
    assert!(!foreign.page().contains("Local answer"));
}
