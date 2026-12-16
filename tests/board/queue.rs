use super::{BASE, ID, Project};
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
};

pub(super) fn write(project: &Path, rows: &str) -> PathBuf {
    let meta = project.metadata().unwrap();
    let path = project.join(".factory/queue.tsv");
    fs::write(&path, format!("v1\t{}:{}\n{rows}", meta.dev(), meta.ino())).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    path
}

fn empty() -> Project {
    let p = Project::new();
    fs::remove_dir(p.report().parent().unwrap()).unwrap();
    p
}

#[test]
fn queue_follows_only_the_matching_issue_into_production() {
    let p = empty();
    assert!(p.render(&[], 0).contains("Sem registos disponíveis"));
    let queue = write(
        &p.0,
        "Org/Tool\t42\tRelatório & \"saldo\"\norg/tool\t51\tRever horários\n",
    );
    let original = fs::read(&queue).unwrap();
    let pt = p.render(&[], 0);
    assert!(pt.contains("Produção") && pt.contains("Por fazer <span>2</span>"));
    assert_eq!(pt.matches("data-state=\"queued\"").count(), 2);
    assert!(pt.contains("2 no quadro · 0 a pedir atenção"));
    assert!(pt.contains("Métricas · 0 tarefas · 0 tentativas"));
    assert!(pt.contains("Relatório &amp; &quot;saldo&quot;") && pt.contains("Rever horários"));
    assert!(!pt.contains("Org/Tool") && !pt.contains("factory decide"));
    let report = format!("{BASE}repository=org/tool\nissue=42\n");
    fs::create_dir(p.report().parent().unwrap()).unwrap();
    fs::write(p.report(), &report).unwrap();
    let running = p.render(&["--lang", "en"], 0);
    assert!(running.contains("Production") && running.contains("In progress <span>1</span>"));
    assert!(running.contains("To do <span>1</span>") && running.contains("Queued"));
    assert!(running.contains("2 on the board · 0 need attention"));
    assert!(running.contains("Metrics · 1 task · 1 attempt"));
    assert_eq!(running.matches("data-state=\"queued\"").count(), 1);
    let other = p
        .report()
        .parent()
        .unwrap()
        .with_file_name("factory.Example124");
    fs::create_dir(&other).unwrap();
    fs::write(
        other.join("report.txt"),
        report.replace("org/tool", "PRIVATE_MARKER/other"),
    )
    .unwrap();
    let page = p.render(&[], 0);
    assert_eq!(page.matches("<article ").count(), 3);
    assert_eq!(page.matches("<strong>Tarefa #42</strong>").count(), 1);
    let single = p.render(&["--run", ID], 0);
    assert_eq!(single.matches("<article ").count(), 1);
    assert!(single.contains("Relatório &amp; &quot;saldo&quot;"));
    assert!(!single.contains("Rever horários") && !single.contains("queued\""));
    assert_eq!(fs::read(&queue).unwrap(), original);
    assert_eq!(fs::read_to_string(p.report()).unwrap(), report);
}

#[test]
fn untrusted_titles_fall_back_to_the_number_without_exposing_markup() {
    let p = empty();
    let rows = format!(
        "org/tool\t1\norg/tool\t2\t<svg onload=PRIVATE_MARKER>\norg/tool\t3\tPRIVATE_MARKER\u{202e}\norg/tool\t4\tPRIVATE_MARKER\nORG/tool\t4\tOld title\norg/tool\t5\tPRIVATE_MARKER{}\norg/tool\t6\tPRIVATE_MARKER\tmore\ninvalid\t7\tPRIVATE_MARKER\norg/tool\t+8\tPRIVATE_MARKER\norg/tool\t9\t{}\n",
        "x".repeat(67),
        "á".repeat(80)
    );
    write(&p.0, &format!("PRIVATE_MARKER\n{rows}org/tool\t10\t  \n"));
    let html = p.render(&[], 0);
    assert_eq!(html.matches("data-state=\"queued\"").count(), 8);
    assert!(html.contains("<strong>Tarefa #10</strong>"));
    for n in 1..=6 {
        assert!(html.contains(&format!("<strong>Tarefa #{n}</strong>")));
    }
    assert!(!html.contains("Old title") && html.contains(&"á".repeat(80)));
}

#[test]
fn stale_public_truncated_or_linked_queues_cannot_name_an_attempt() {
    let original = empty();
    let p = Project::new();
    fs::write(
        p.report(),
        format!("{BASE}repository=org/tool\nissue=42\nstate=failed\n"),
    )
    .unwrap();
    let check = || {
        let board = p.render(&[], 0);
        assert!(board.contains("<strong>Tarefa #42</strong>"));
        assert_eq!(board.matches("<article ").count(), 1);
        assert!(board.contains("Interrompidas <b>1</b>"));
    };
    let rows = "org/tool\t42\tPRIVATE_MARKER\norg/tool\t50\tPRIVATE_MARKER\n";
    let stale = write(&original.0, rows);
    let path = p.0.join(".factory/queue.tsv");
    fs::copy(stale, &path).unwrap();
    check();
    write(&p.0, rows.trim_end());
    check();
    write(&p.0, &format!("{rows}{}\n", "x".repeat(65536)));
    check();
    write(&p.0, rows);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    check();
    write(&p.0, rows);
    let outside = p.0.join("outside");
    fs::rename(&path, &outside).unwrap();
    symlink(&outside, &path).unwrap();
    check();
    fs::remove_file(&path).unwrap();
    fs::hard_link(&outside, &path).unwrap();
    check();
    fs::remove_file(&path).unwrap();
    write(&p.0, rows);
    let dir = p.0.join(".factory");
    let moved = p.0.join("moved");
    fs::rename(&dir, &moved).unwrap();
    symlink(moved, dir).unwrap();
    assert!(p.render(&[], 0).contains("Sem registos disponíveis"));
}

#[test]
fn queued_titles_preserve_retries_decisions_and_completed_baselines() {
    use super::metrics::{SECOND, write as record};
    let p = Project::new();
    write(
        &p.0,
        "org/tool\t1\tWaiting\norg/tool\t2\tRetry\norg/tool\t3\tProposal\norg/tool\t4\tBaseline\norg/tool\t5\tStarted\n",
    );
    let run = |id, issue, text: &str| {
        record(
            &p,
            id,
            "report.txt",
            &format!("repository=org/tool\nissue={issue}\n{text}"),
        )
    };
    let stopped = format!("{BASE}state=failed\n");
    let older = run(ID, 2, BASE);
    fs::File::open(older)
        .unwrap()
        .set_modified(std::time::SystemTime::UNIX_EPOCH)
        .unwrap();
    run(SECOND, 2, &stopped);
    let hash = "a".repeat(64);
    run(
        "factory.Example125",
        3,
        &format!(
            "{BASE}file=src/lib.rs\nbranch=main\nrevision={}\ngoal_sha256={hash}\nbase_sha256={hash}\nacceptance_sha256={hash}\ncandidate_passed=83\ncandidate_satisfied=true\ndispatch=reviewer\nreview=approved\ncandidate_sha256={hash}\npatch_sha256={hash}\nelapsed_ms=12\nstate=review_required\n",
            "a".repeat(40)
        ),
    );
    run(
        "factory.Example126",
        4,
        "profile=Rust\nbase_passed=1\nbase_satisfied=true\nstate=already_satisfied\n",
    );
    run("factory.Example127", 5, BASE);
    let page = p.render(&[], 0);
    for expected in [
        "Por fazer <span>1</span>",
        "Em execução <span>1</span>",
        "Precisa de ti <span>2</span>",
        "Concluído <span>1</span>",
        "5 no quadro · 2 a pedir atenção",
        "Decisões pendentes <b>1</b>",
        "Interrompidas <b>1</b>",
        "data-attempts=\"2\"",
        "Tarefa #3 · Proposal",
        "factory decide",
        ID,
        SECOND,
    ] {
        assert!(page.contains(expected), "missing {expected}");
    }
    assert_eq!(page.matches("<article ").count(), 5);
    assert_eq!(
        page.matches("<strong>Tarefa #2 · Retry</strong>").count(),
        1
    );
    let first = p.render(&["--run", ID], 0);
    assert!(first.contains("Tarefa #2 · Retry") && !first.contains(SECOND));
    assert!(!first.contains("Proposal") && !first.contains("Waiting"));
}
