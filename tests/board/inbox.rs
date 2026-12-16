use super::{ID, Project, efficiency, metrics::write, queue};
use std::fs;

const SCOPE: &str = "factory.PlanRun001";
const TEST: &str = "factory.PlanRun002";
const ASK: &str = "factory.PlanRun003";
const QA: &str = "factory.TestRun001";
const CLOCK: u64 = 1709164800123;

fn hash(p: &Project, text: &str) -> String {
    efficiency::write(&p.0.join("key"), text)
}

fn plan(p: &Project, id: &str, n: u64, seq: u64) -> String {
    let dir = p.0.join(".factory").join(id);
    fs::create_dir(&dir).unwrap();
    let text = format!(
        "profile=Rust\nrepository=PRIVATE_MARKER/tool\nissue={n}\nbranch=main\nrevision={}\ngoal_sha256={}\nbase_sha256={}\ncriterion=PRIVATE_MARKER\nfile=src/main.rs\n",
        "a".repeat(40),
        "b".repeat(64),
        "c".repeat(64)
    );
    let sha = efficiency::write(&dir.join("plan.txt"), &text);
    let project = hash(p, p.0.canonicalize().unwrap().to_str().unwrap());
    let task = hash(p, &format!("private_marker/tool#{n}"));
    write(
        p,
        id,
        "stages-v1.tsv",
        &format!(
            "v1\tplan\t{id}\t{id}\nbegin\tworker\tproduct\tcodex\nend\tok\t0\nbegin\tworker\tarchitect\tcodex\nend\tok\t8\n"
        ),
    );
    let mut events = format!("v1\t{project}\t{task}\tplan\t{id}\t{id}\n");
    for (i, label) in [
        "start\t-",
        "begin\tproduct",
        "end\tproduct",
        "begin\tarchitect",
        "end\tarchitect",
        &format!("output\t{sha}"),
    ]
    .iter()
    .enumerate()
    {
        events += &format!("{}\t{CLOCK}\t{label}\n", seq + i as u64);
    }
    write(p, id, &format!("history-{id}.tsv"), &events);
    sha
}

fn generated(p: &Project) -> String {
    let sha = plan(p, TEST, 2, 10);
    let dir = p.0.join(".factory").join(TEST);
    let test = efficiency::write(&dir.join("acceptance.rs"), "PRIVATE_MARKER");
    let review = efficiency::write(
        &dir.join("review.txt"),
        &format!("plan_sha256={sha}\nacceptance_sha256={test}\n"),
    );
    let project = hash(p, p.0.canonicalize().unwrap().to_str().unwrap());
    let task = hash(p, "private_marker/tool#2");
    write(
        p,
        TEST,
        &format!("qa-{QA}.tsv"),
        &format!("v1\tqa\t{QA}\t{TEST}\nbegin\tworker\tqa\tcodex\nend\tok\t7\n"),
    );
    write(
        p,
        TEST,
        &format!("history-{QA}.tsv"),
        &format!(
            "v1\t{project}\t{task}\tqa\t{QA}\t{TEST}\n16\t{CLOCK}\tstart\t-\n17\t{CLOCK}\tbegin\tqa\n18\t{CLOCK}\tend\tqa\n19\t{CLOCK}\toutput\t{review}\n"
        ),
    );
    review
}

fn question(p: &Project, sha: &str, text: &str) -> std::path::PathBuf {
    let path = queue::write(
        &p.0,
        &format!("PRIVATE_MARKER/tool\t3\t{ASK}\t{sha}\t{CLOCK}\t{text}\n"),
    );
    let questions = path.with_file_name("questions.tsv");
    fs::rename(path, &questions).unwrap();
    questions
}

fn proposal(p: &Project) {
    let hash = "d".repeat(64);
    let text = format!(
        "repository=PRIVATE_MARKER/tool\nissue=4\n{}file=src/lib.rs\nbranch=main\nrevision={}\ngoal_sha256={hash}\nbase_sha256={hash}\nacceptance_sha256={hash}\ncandidate_passed=83\ncandidate_satisfied=true\ndispatch=reviewer\nreview=approved\ncandidate_sha256={hash}\npatch_sha256={hash}\nproposal_ready_utc_ms={CLOCK}\nelapsed_ms=12\nstate=review_required\n",
        super::BASE,
        "a".repeat(40)
    );
    fs::write(p.report(), text).unwrap();
}

#[test]
fn inbox_shares_the_four_current_decisions_in_both_languages() {
    let p = Project::new();
    let scope = plan(&p, SCOPE, 1, 1);
    let test = generated(&p);
    let ask = plan(&p, ASK, 3, 20);
    question(&p, &ask, "Incluir clientes inativos?");
    proposal(&p);
    queue::write(
        &p.0,
        "PRIVATE_MARKER/tool\t1\tRever totais & saldo\nPRIVATE_MARKER/tool\t3\tClientes\n",
    );
    let page = p.render(&[], 0);
    for marker in [
        "Visão geral",
        "Produção",
        "Decisões pendentes <b>4</b>",
        "4 a pedir atenção",
        "Precisa de ti <span>4</span>",
        "Incluir clientes inativos?",
        "Rever totais &amp; saldo",
        "data-wait=\"1709164800123\"",
        &scope,
        &test,
        &ask,
    ] {
        assert!(page.contains(marker), "missing {marker}");
    }
    for (gate, id) in [
        ("scope", SCOPE),
        ("test", QA),
        ("question", ASK),
        ("proposal", ID),
    ] {
        assert_eq!(page.matches(&format!("data-gate=\"{gate}\"")).count(), 1);
        assert!(page.contains(&format!("aria-controls=\"gate-{id}\"")));
        assert!(page.contains(&format!("id=\"gate-{id}\"")));
    }
    assert_eq!(page.matches(&format!(r#"data-wait="{CLOCK}""#)).count(), 4);
    let en = p.render(&["--lang", "en"], 0);
    for item in [
        "Overview",
        "Pending decisions <b>4</b>",
        "Review plan scope",
        "Review generated test",
        "Review proposal",
        "Clarify requirement",
        "role=\"tablist\"",
        "ArrowRight",
        "aria-selected",
        "showModal()",
    ] {
        assert!(en.contains(item), "{item}");
    }
    assert_eq!(en, p.render(&["--lang", "en"], 0));
    let one = p.render(&["--run", ID], 0);
    assert!(
        one.contains("Decisões pendentes <b>1</b>")
            && !one.contains(ASK)
            && !one.contains("inativos")
    );
    fs::write(p.report().with_file_name("decision.txt"), "wrong\n").unwrap();
    for _ in 0..2 {
        let page = p.render(&[], 0);
        assert!(page.contains("Decisões pendentes <b>3</b>"));
        assert!(page.contains("Verificar registos <b>1</b>") && !page.contains("factory decide"));
    }
}

#[test]
fn inbox_never_infers_questions_or_revives_stale_requests() {
    let p = Project::new();
    let ask = plan(&p, ASK, 3, 1);
    let file = question(&p, &ask, "Enviar agora?");
    let saved = fs::read_to_string(&file).unwrap();
    fs::write(
        p.report(),
        "profile=Node\nerror=PRIVATE_MARKER?\nstate=failed\n",
    )
    .unwrap();
    let html = || p.render(&[], 0);
    assert!(html().contains("Enviar agora?"));
    for data in [
        saved.replace("\t3\t", "\t2\t"),
        saved.replace(&ask, &"e".repeat(64)),
        saved.replace(ASK, SCOPE),
        saved.replace("Enviar agora?", "<script>PRIVATE_MARKER</script>"),
        saved.trim_end().into(),
        format!("{saved}{}\n", saved.lines().nth(1).unwrap()),
    ] {
        fs::write(&file, data).unwrap();
        let page = html();
        assert!(!page.contains("Enviar agora?") && !page.contains("data-gate=\"question\""));
        assert!(page.contains("Interrompidas <b>1</b>"));
    }
    fs::write(&file, &saved).unwrap();
    plan(&p, SCOPE, 3, 10);
    let page = html();
    assert!(
        !page.contains("Enviar agora?")
            && page.contains("Decisões pendentes <b>1</b>")
            && page.contains(&format!("id=\"gate-{SCOPE}\""))
    );
    fs::write(p.0.join(".factory").join(SCOPE).join("plan.txt"), "changed").unwrap();
    let page = html();
    assert!(!page.contains("Enviar agora?") && page.contains("Decisões pendentes <b>0</b>"));
}

#[test]
fn inbox_skips_unproven_tests_and_superseded_proposals() {
    let p = Project::new();
    generated(&p);
    proposal(&p);
    assert!(p.render(&[], 0).contains("Decisões pendentes <b>2</b>"));
    write(&p, TEST, "acceptance.rs", "changed");
    let older = p.report();
    fs::File::open(&older)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH)
        .unwrap();
    write(
        &p,
        super::metrics::SECOND,
        "report.txt",
        "profile=Node\nrepository=PRIVATE_MARKER/tool\nissue=4\nstate=failed\n",
    );
    let page = p.render(&[], 0);
    assert!(!page.contains("factory decide") && page.contains("Decisões pendentes <b>0</b>"));
}

#[test]
fn inbox_does_not_offer_another_approval_when_a_delivery_receipt_is_broken() {
    let p = Project::new();
    proposal(&p);
    write(&p, ID, "delivery.tsv", "PRIVATE_MARKER\n");
    let page = p.render(&[], 0);
    assert!(!page.contains("factory decide") && page.contains("Decisões pendentes <b>0</b>"));
    assert!(page.contains("Verificar registos <b>1</b>"));
}

#[test]
fn inbox_replaces_a_dated_proposal_when_the_task_has_a_later_plan() {
    let p = Project::new();
    proposal(&p);
    let project = hash(&p, p.0.canonicalize().unwrap().to_str().unwrap());
    let task = hash(&p, "private_marker/tool#4");
    write(
        &p,
        ID,
        "stages-v1.tsv",
        &format!("v1\trun\t{ID}\t-\nbegin\tworker\tengineer\tcodex\nend\tok\t7\n"),
    );
    write(
        &p,
        ID,
        &format!("history-{ID}.tsv"),
        &format!(
            "v1\t{project}\t{task}\trun\t{ID}\t-\n1\t{CLOCK}\tstart\t-\n2\t{CLOCK}\tbegin\tengineer\n3\t{CLOCK}\tend\tengineer\n"
        ),
    );
    assert!(p.render(&[], 0).contains("data-gate=\"proposal\""));
    plan(&p, SCOPE, 4, 10);
    let page = p.render(&[], 0);
    assert_eq!(page.matches("data-gate=").count(), 1);
    assert!(page.contains("data-gate=\"scope\"") && !page.contains("factory decide"));
    assert!(page.contains("Proposta pronta"));
    write(&p, SCOPE, "plan.txt", "changed");
    let page = p.render(&[], 0);
    assert!(!page.contains("factory decide") && page.contains("Decisões pendentes <b>0</b>"));
}

#[test]
fn inbox_requires_the_same_question_owner_and_never_uses_a_qa_or_proposal_id() {
    use std::os::unix::fs::PermissionsExt;
    let p = Project::new();
    proposal(&p);
    let sha = plan(&p, ASK, 3, 1);
    let file = question(&p, &sha, "Quem valida?");
    let saved = fs::read_to_string(&file).unwrap();
    let no_question = || {
        let page = p.render(&[], 0);
        assert!(page.contains("data-gate=\"proposal\"") && !page.contains("Quem valida?"));
    };
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    no_question();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    for changed in [
        saved.replacen("v1\t", "v1\t0", 1),
        saved.replace(&CLOCK.to_string(), "bogus"),
        saved
            .replace("\t3\t", "\t4\t")
            .replace(ASK, ID)
            .replace(&sha, &"d".repeat(64)),
        saved
            .replace("\t3\t", "\t4\t")
            .replace(ASK, ID)
            .replace(&sha, &"d".repeat(64))
            .repeat(2),
    ] {
        fs::write(&file, changed).unwrap();
        no_question();
    }
    fs::write(&file, saved.replace(&CLOCK.to_string(), "-")).unwrap();
    let page = p.render(&[], 0);
    assert!(page.contains("Quem valida?") && page.contains("Espera desconhecida"));
}

#[test]
fn inbox_a_gap_in_the_qa_history_blocks_the_test_in_both_views() {
    let p = Project::new();
    generated(&p);
    write(&p, TEST, "qa-factory.BrokenQA00.tsv", "not a trace\n");
    let page = p.render(&[], 0);
    assert!(page.contains("Verificar os registos"));
    assert!(!page.contains("data-gate=\"test\""));
    assert!(!page.contains("Rever o teste gerado"));
}

#[path = "inbox/answers.rs"]
mod answers;
