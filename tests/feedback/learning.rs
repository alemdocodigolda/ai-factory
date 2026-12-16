use super::*;

fn learning(page: &str) -> &str {
    page.split_once(r#"<div id="learning" role="tabpanel""#)
        .expect("Learning panel")
        .1
        .split_once("</div>")
        .unwrap()
        .0
}

fn dated(p: &Project, run: &str, issue: u32, mut sequence: u32) -> PathBuf {
    let dir = p.attempt(run, issue, None);
    let hash = |s: &str| {
        let path = p.0.join("key");
        fs::write(&path, s).unwrap();
        digest(&path)
    };
    let project = hash(p.0.canonicalize().unwrap().to_str().unwrap());
    let task = hash(&format!("private/project#{issue}"));
    let mut trace = format!("v1\t{project}\t{task}\trun\t{run}\t-\n");
    for event in [
        "start\t-",
        "begin\tbase",
        "end\tbase",
        "begin\tqa",
        "end\tqa",
        "begin\treviewer",
        "end\treviewer",
    ] {
        trace += &format!("{sequence}\t1700000000000\t{event}\n");
        sequence += 1;
    }
    fs::write(dir.join(format!("history-{run}.tsv")), trace).unwrap();
    dir
}

#[test]
fn learning_counts_current_attempts_and_links_the_exact_role() {
    let p = Project::new();
    let dirs = [
        dated(&p, ID, 17, 1),
        dated(&p, B, 17, 10),
        dated(&p, C, 22, 20),
    ];
    let old = p.note(ID, &INPUT.replace("CA-01", "CA-02"));
    let active = format!("{INPUT}supersedes={old}\n");
    let id = p.note(ID, &active);
    assert_eq!(id, p.note(ID, &active));
    let path = dirs[0].join("feedback.tsv");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(path, text.repeat(2)).unwrap();
    p.note(B, INPUT);
    p.note(C, INPUT);
    let before = dirs.each_ref().map(|d| history::snapshot(d));
    let cli = p.recurring();
    assert!(cli.contains("group=problem profile=Node stage=qa category=missed_requirement criterion=CA-01 reason=- attempts=3 tasks=2"));
    let page = p.board(&["--lang", "en"]);
    assert_eq!(page, p.board(&["--lang", "en"]));
    let panel = learning(&page);
    assert!(page.contains(
        r#"aria-controls="learning" aria-selected="false" tabindex="-1">Learning</button>"#
    ));
    for label in [
        "QA",
        "CA-01",
        "Missed requirement",
        "2 tasks",
        "3 attempts",
        "Problem",
    ] {
        assert!(panel.contains(label), "{label}");
    }
    for secret in [old, id, digest(&p.report()), "CA-02".into()] {
        assert!(!page.contains(&secret));
    }
    for (run, issue) in [(ID, 17), (B, 17), (C, 22)] {
        assert!(panel.contains(&format!("#{issue} · {run}")));
        for target in ["stage", "worker"] {
            let key = format!("{target}-{run}-qa");
            assert_eq!(
                panel.matches(&format!(r#"aria-controls="{key}""#)).count(),
                1
            );
            assert_eq!(page.matches(&format!(r#"id="{key}""#)).count(), 1);
        }
        assert!(!panel.contains(&format!("stage-{run}-reviewer")));
    }
    assert!(!p.board(&["--run", ID]).contains("learning-tab"));
    assert_eq!(before, dirs.each_ref().map(|d| history::snapshot(d)));
}

#[test]
fn learning_keeps_stops_challenges_and_positive_checks_separate() {
    let p = Project::new();
    p.attempt(ID, 17, Some("timeout"));
    p.attempt(B, 17, Some("approval_refused"));
    p.attempt(C, 22, None);
    p.note(B, INPUT);
    p.note(C, &INPUT.replace("missed_requirement", "useful_result"));
    p.note(C, &INPUT.replace("role=qa", "role=reviewer"));
    p.note(C, &INPUT.replace("missed_requirement", "unnecessary_step"));
    p.note(C, &INPUT.replace("PRIVATE_NOTE", "Deadline of two seconds"));
    let cli = p.recurring();
    let page = p.board(&[]);
    let panel = learning(&page);
    assert_eq!(cli.matches("group=").count(), 6);
    assert_eq!(panel.matches("data-kind=").count(), 6);
    assert_eq!(panel.matches(" · 1 tarefa · 1 tentativa</span>").count(), 6);
    for text in [
        "Paragem confirmada · Tempo esgotado.",
        "Sem critério",
        "Contestação humana",
        "Resultado útil",
        "Passo desnecessário",
        "Requisito em falta",
        "Revisão",
        "1 tarefa",
        "1 tentativa",
        "Etapa por verificar",
    ] {
        assert!(panel.contains(text), "{text}");
    }
    assert!(panel.contains(&format!(r#"aria-controls="attempt-{C}""#)));
    assert!(page.contains(&format!(r#"id="attempt-{C}""#)));
    assert!(!panel.contains("stage-") && !panel.contains("worker-"));
    history::evolution(&page, &[("proposals", 0), ("pending", 0)]);
    p.note(ID, &INPUT.replace("PRIVATE_NOTE", "timeout"));
    let linked = p.board(&["--lang", "en"]);
    let panel = learning(&linked);
    assert_eq!(panel.matches("Confirmed stop").count(), 1);
    assert!(panel.contains("Confirmed stop · Missed requirement · Time limit reached."));
    assert_eq!(panel.matches("data-kind=").count(), 6);
}

#[test]
fn learning_keeps_verified_groups_and_marks_missing_or_unsafe_records() {
    let p = Project::new();
    let foreign = Project::new();
    for project in [&p, &foreign] {
        project.attempt(ID, 17, None);
        project.note(ID, INPUT);
    }
    let dir = dated(&p, B, 18, 1);
    p.note(B, &INPUT.replace("CA-01", "CA-03"));
    let path = p.dir().join("feedback.tsv");
    let original = fs::read_to_string(&path).unwrap();
    let check = || {
        let page = p.board(&["--lang", "en"]);
        let panel = learning(&page);
        assert!(panel.contains("Attempts without verified observations · 1"));
        assert!(panel.contains("CA-03"));
        assert!(!panel.contains("CA-01"));
        assert!(!panel.contains(ID));
        assert!(!page.contains("UNTRUSTED"));
    };
    fs::write(&path, original.replace("PRIVATE_NOTE", "UNTRUSTED")).unwrap();
    check();
    fs::copy(foreign.dir().join("feedback.tsv"), &path).unwrap();
    check();
    fs::remove_file(&path).unwrap();
    check();
    symlink(foreign.dir().join("feedback.tsv"), &path).unwrap();
    check();
    fs::remove_file(&path).unwrap();
    fs::write(&path, original).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::remove_file(p.report()).unwrap();
    check();
    fs::remove_file(dir.join("stages-v1.tsv")).unwrap();
    let page = p.board(&["--lang", "en"]);
    let panel = learning(&page);
    assert!(
        panel.contains("Unresolved")
            && panel.contains("Attempts without verified observations · 2")
    );
    assert!(!panel.contains("stage-") && !panel.contains("worker-"));
}

#[test]
fn learning_keeps_a_stage_stop_out_of_worker_activity() {
    let p = Project::new();
    let empty = p.board(&[]);
    assert!(learning(&empty).contains("Sem observações verificáveis."));
    let dir = dated(&p, ID, 17, 1);
    let history = dir.join(format!("history-{ID}.tsv"));
    let times = fs::read_to_string(&history).unwrap();
    let start = times.lines().take(4).collect::<Vec<_>>().join("\n");
    fs::write(&history, format!("{start}\n")).unwrap();
    fs::write(
        dir.join("stages-v1.tsv"),
        format!("v1\trun\t{ID}\t-\nbegin\tbase\t-\t-\nend\tfailed\t2\nstop\tchecks_failed\n"),
    )
    .unwrap();
    fs::write(p.report(),format!("profile=Node\nrepository=PRIVATE/project\nissue=17\nbase_sha256={}\nstop_stage=base\nstop_reason=checks_failed\nstate=failed\n","a".repeat(64))).unwrap();
    let page = p.board(&["--lang", "en"]);
    let panel = learning(&page);
    assert!(
        panel.contains("Confirmed stop · Checks failed.")
            && panel.contains("Baseline · No criterion")
    );
    assert!(panel.contains(&format!("stage-{ID}-base")));
    assert!(!panel.contains("worker-"));
    assert!(panel.contains("Attempts without verified observations · 0"));
    fs::write(&history, format!("{start}\ninvalid\n")).unwrap();
    let page = p.board(&["--lang", "en"]);
    let panel = learning(&page);
    assert!(panel.contains("Stage unverified"));
    assert!(panel.contains(&format!("attempt-{ID}")));
    assert!(!panel.contains("stage-") && !panel.contains("worker-"));
    let report = fs::read_to_string(p.report()).unwrap();
    fs::write(
        p.report(),
        report.replace("stop_stage=base", "stop_stage=candidate"),
    )
    .unwrap();
    fs::write(
        dir.join("stages-v1.tsv"),
        format!("v1\trun\t{ID}\t-\nbegin\tcandidate\t-\t-\nend\tfailed\t2\nstop\tchecks_failed\n"),
    )
    .unwrap();
    assert!(learning(&p.board(&[])).contains("Proposta · Sem critério"));
}

#[test]
fn follow_up_keeps_project_fixtures_private_and_simulations_inconclusive() {
    let p = Project::new();
    p.attempt(ID, 17, None);
    p.note(ID, INPUT);
    let local = p.0.join(".factory");
    let revision = local.join("revision.tsv");
    let pairs = local.join("pairs.tsv");
    assert!(!p.board(&[]).contains("<section data-follow-up="));
    let before = history::snapshot(&p.dir());
    let check = || {
        let page = p.board(&["--lang", "en"]);
        assert!(page.starts_with("<!doctype html>"));
        assert!(page.contains(r#"<section data-follow-up="inconclusive""#));
        assert!(page.contains("Inconclusive") && page.contains("CA-01"));
        assert!(!page.contains("<details data-pair"));
        assert!(!page.contains("PRIVATE_") && !page.contains("follow_up="));
        assert!(!p.board(&["--run", ID]).contains("<section data-follow-up="));
    };
    fs::write(&pairs, "PRIVATE_PAIRS\n").unwrap();
    fs::set_permissions(&pairs, fs::Permissions::from_mode(0o600)).unwrap();
    check();
    let simulated = "origin=simulated\ncurrent=PRIVATE_OLD\nproposed=PRIVATE_NEW\ntarget=PRIVATE_CASE\nreserved=PRIVATE_RESERVE\nwithheld_when_drafting=true\n";
    fs::write(&revision, simulated).unwrap();
    fs::set_permissions(&revision, fs::Permissions::from_mode(0o600)).unwrap();
    check();
    fs::write(&revision, simulated.replace("simulated", "live")).unwrap();
    check();
    fs::remove_file(&revision).unwrap();
    symlink(&pairs, &revision).unwrap();
    check();
    assert_eq!(fs::read_to_string(&pairs).unwrap(), "PRIVATE_PAIRS\n");
    assert_eq!(before, history::snapshot(&p.dir()));
}
