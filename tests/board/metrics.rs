use super::*;

pub(super) const SECOND: &str = "factory.Example124";
pub(super) const PLAN: &str = "factory.PlanRun001";
pub(super) const QA: &str = "factory.TestRun001";

pub(super) fn write(p: &Project, id: &str, name: &str, text: &str) -> PathBuf {
    let dir = p.0.join(".factory").join(id);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, text).unwrap();
    path
}

#[test]
fn progress_distinguishes_empty_partial_and_verified_evidence() {
    let p = Project::new();
    write(
        &p,
        PLAN,
        "stages-v1.tsv",
        &format!("v1\tplan\t{PLAN}\t{PLAN}\n"),
    );
    assert!(!p.render(&[], 0).contains("class=\"evolution\""));
    fs::write(p.report(), "profile=Node\nstate=failed\n").unwrap();
    let partial = p.render(&[], 0);
    for label in [
        "Evolução da Factory",
        "data-unresolved=\"1\"",
        "data-verified=\"0\"",
        "data-pending=\"1\"",
        "Sem tentativas verificadas",
    ] {
        assert!(partial.contains(label), "{label}");
    }
    let header = format!(
        "task=factory version\nagent=codex\nprovider=OpenAI\nbase_sha256={}\n",
        "a".repeat(64)
    );
    let bad = format!(
        "{header}stop_stage=base\nstop_reason=checks_failed\nautomatic_feedback=checks_failed\nstate=failed\n"
    );
    write(&p, ID, "report.txt", &bad);
    let second = write(&p, SECOND, "report.txt", &bad);
    let page = p.render(&["--lang", "en"], 0);
    for label in [
        "Factory progress",
        "data-verified=\"2\"",
        "data-tasks=\"2\"",
        "data-extra=\"0\"",
        "data-checks=\"2\"",
        "data-unresolved=\"0\"",
        "data-pending=\"0\"",
        "data-proposals=\"1\"",
        "Reproduce the first failing check",
        "data-action=\"manual_review\"",
    ] {
        assert!(page.contains(label), "{label}");
    }
    assert!(!page.contains("Atualização em pausa"));
    let selected = p.render(&["--run", ID], 0);
    assert!(selected.contains("data-signal=\"checks_failed\""));
    assert!(!selected.contains("class=\"evolution\"") && !selected.contains(SECOND));
    fs::write(&second, format!("{header}base_passed=3\nbase_satisfied=true\nautomatic_feedback=already_satisfied\nstate=already_satisfied\n")).unwrap();
    let page = p.render(&[], 0);
    assert!(page.contains("data-proposals=\"0\""));
    assert!(page.contains("data-checks=\"1\""));
    let history = page
        .split_once("class=\"recent\"")
        .unwrap()
        .1
        .split_once("</ol>")
        .unwrap()
        .0;
    assert!(history.find(SECOND).unwrap() < history.find(ID).unwrap());
    assert!(history.contains("Objetivo já cumprido") && history.contains("Falha na verificação"));
    assert_eq!(page, p.render(&[], 0));
}

#[test]
fn progress_limits_the_recent_list_without_dropping_older_failures() {
    let p = Project::new();
    let report = format!(
        "task=factory version\nagent=codex\nbase_sha256={}\nautomatic_feedback=failed\nstate=failed\n",
        "a".repeat(64)
    );
    for i in 123..132 {
        let run = format!("factory.Example{i}");
        let path = write(&p, &run, "report.txt", &report);
        fs::File::open(path)
            .unwrap()
            .set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(i))
            .unwrap();
    }
    let html = p.render(&["--lang", "en"], 0);
    assert!(html.contains("data-verified=\"9\""));
    assert!(html.contains("data-checks=\"0\""));
    let recent = html
        .split_once("class=\"recent\"")
        .unwrap()
        .1
        .split_once("</ol>")
        .unwrap()
        .0;
    assert_eq!(recent.matches("Other failure").count(), 8);
    assert!(!recent.contains(ID));
    assert!(recent.contains("factory.Example131"));
    assert_eq!(html.matches("data-signal=\"failed\"").count(), 9);
}

#[test]
fn progress_ignores_unsafe_notes_without_losing_verified_outcomes() {
    let p = Project::new();
    let path = write(
        &p,
        ID,
        "report.txt",
        &format!(
            "task=factory version\nagent=codex\nbase_sha256={}\nbase_passed=3\nbase_satisfied=true\nautomatic_feedback=already_satisfied\nstate=already_satisfied\n",
            "a".repeat(64)
        ),
    );
    let outside = p.0.join("private.txt");
    fs::write(&outside, "PRIVATE_MARKER").unwrap();
    symlink(&outside, path.with_file_name("feedback.tsv")).unwrap();
    let page = p.render(&["--lang", "en"], 0);
    for label in [
        "data-verified=\"1\"",
        "data-unresolved=\"0\"",
        "data-pending=\"1\"",
        "data-proposals=\"0\"",
        "Incomplete proposal history",
        "Proposals · partial data",
    ] {
        assert!(page.contains(label), "{label}");
    }
    assert!(!page.contains("No recurring problems"));
    assert_eq!(fs::read_to_string(outside).unwrap(), "PRIVATE_MARKER");
}

fn failed(p: &Project, id: &str, time: u64, usage: &str) {
    write(
        p,
        id,
        "report.txt",
        &format!(
            "{BASE}repository=team/tool\nissue=42\nstop_stage=engineer\nstop_reason=timeout\nstate=failed\n"
        ),
    );
    let header = format!("v1\trun\t{id}\t{PLAN}\n");
    write(
        p,
        id,
        "stages-v1.tsv",
        &format!(
            "{header}begin\tbase\t-\t-\nend\tok\t0\nbegin\tworker\tengineer\tcodex\nend\tfailed\t{time}\nstop\ttimeout\n"
        ),
    );
    write(
        p,
        id,
        &format!("usage-{id}.tsv"),
        &format!("{header}worker\tengineer\tcodex\tOpenAI\t-\t{usage}\n"),
    );
}

#[test]
fn shared_preparation_and_two_failed_attempts_are_counted_once_per_refresh() {
    let p = Project::new();
    failed(&p, ID, 10, "12\t0\t2\t-\t0.10\tUSD");
    failed(&p, SECOND, 11, "8\t-\t-\t-\t0.03\tEUR");
    write(
        &p,
        "factory.Example125",
        "report.txt",
        "profile=Node\nbase_passed=3\nbase_satisfied=true\nstate=already_satisfied\n",
    );
    write(
        &p,
        PLAN,
        "stages-v1.tsv",
        &format!(
            "v1\tplan\t{PLAN}\t{PLAN}\nbegin\tworker\tproduct\tcodex\nend\tok\t9\nbegin\tworker\tarchitect\tclaude\nend\tok\t17\n"
        ),
    );
    let qa = write(
        &p,
        PLAN,
        &format!("qa-{QA}.tsv"),
        &format!("v1\tqa\t{QA}\t{PLAN}\nbegin\tworker\tqa\tcodex\nend\tok\t20\n"),
    );
    let original = fs::read(&qa).unwrap();
    let en = p.render(&["--lang", "en"], 0);
    assert_eq!(en, p.render(&["--lang", "en"], 0));
    for marker in [
        "2 tasks · 3 attempts",
        "Run traces 2/3",
        "Run stopped · 2",
        "Already satisfied · 1",
        "Run · Engineering</th><td>2/2</td><td>21 ms</td><td>11 ms",
        "Planning · Product</th><td>1/1</td><td>9 ms",
        "QA · QA</th><td>1/1</td><td>20 ms",
        "Time limit reached. · 2",
        "20 (2/4)",
        "0 (1/4)",
        "2 (1/4)",
        "0.10 USD (1/4)",
        "0.03 EUR (1/4)",
    ] {
        assert!(en.contains(marker), "{marker}");
    }

    assert_eq!(en.matches("data-state=\"").count(), 2);
    let pt = p.render(&[], 0);
    for marker in [
        "2 tarefas · 3 tentativas",
        "Registos de execução 2/3",
        "Tempo esgotado. · 2",
        "Execução · Engenharia",
        "Planeamento · Produto",
    ] {
        assert!(pt.contains(marker), "{marker}");
    }
    let one = p.render(&["--run", ID, "--lang", "en"], 0);
    assert!(one.contains("1 task · 1 attempt</summary>") && one.contains("Run traces 1/1"));
    assert!(one.contains("12 (1/1)") && one.contains("0 (1/1)"));
    for marker in ["EUR", "Planning · Product", "QA · QA", SECOND] {
        assert!(!one.contains(marker), "{marker}");
    }
    assert_eq!(fs::read(qa).unwrap(), original);
}

#[test]
fn missing_invalid_or_linked_metrics_never_reveal_text_or_invent_samples() {
    let p = Project::new();
    failed(&p, ID, 0, "5\t1\t0\t-\t0.00\tUSD");
    let dir = p.report().parent().unwrap().to_owned();
    let usage = dir.join(format!("usage-{ID}.tsv"));
    let trace = dir.join("stages-v1.tsv");
    let text = fs::read_to_string(&usage).unwrap();
    let row = text.lines().last().unwrap();
    let render = || p.render(&["--lang", "en"], 0);
    for bad in [
        text.replace(ID, SECOND),
        format!("{text}{row}\n"),
        text.replace("engineer", "qa"),
        text.replace("OpenAI", "PRIVATE_MARKER"),
        text.repeat(600),
        text.replace("codex", "claude"),
        text.replace(PLAN, "-"),
    ] {
        fs::write(&usage, bad).unwrap();
        let page = render();
        assert!(page.contains("— (0/1)") && !page.contains("5 (1/1)"));
    }
    fs::remove_file(&usage).unwrap();
    let outside = p.0.join("sentinel");
    fs::write(&outside, &text).unwrap();
    symlink(&outside, &usage).unwrap();
    assert!(!render().contains("5 (1/1)"));
    fs::write(
        &trace,
        format!("v1\trun\t{ID}\t-\nbegin\tworker\tengineer\tcodex\n"),
    )
    .unwrap();
    let page = render();
    assert!(page.contains("Run · Engineering</th><td>0/1</td><td>—</td><td>—"));
    for body in [
        "begin\tworker\t<script>PRIVATE_MARKER\tcodex\n",
        "begin\tbase\t-\t-\nend\tok\t2\nbegin\tbase\t-\t-\n",
        "begin\tbase\t-\t-\nend\tfailed\t1\nstop\tPRIVATE_MARKER\n",
        "begin\tbase\t-\t-\nend\tok\t1\nstop\ttimeout\n",
        "begin\tbase\t-\t-\nend\tok\t1",
    ] {
        fs::write(&trace, format!("v1\trun\t{ID}\t-\n{body}")).unwrap();
        assert!(render().contains("Run traces 0/1"));
    }
    fs::remove_file(&trace).unwrap();
    symlink(&outside, &trace).unwrap();
    assert!(render().contains("Run traces 0/1"));
    assert_eq!(fs::read_to_string(outside).unwrap(), text);
}

#[test]
fn respects_adapter_units_nonnegative_money_and_partial_preparation() {
    let p = Project::new();
    failed(&p, ID, 0, "1\t-2\t2\t5\t0.010001\tUSD");
    failed(&p, SECOND, 1, "1\t3\t1\t0\t1.99\tUSD");
    write(
        &p,
        PLAN,
        "stages-v1.tsv",
        &format!(
            "v1\tplan\t{PLAN}\t{PLAN}\nbegin\tworker\tarchitect\tclaude\nend\tfailed\t2\nstop\tinvalid_response\n"
        ),
    );
    write(
        &p,
        PLAN,
        &format!("usage-{PLAN}.tsv"),
        &format!(
            "v1\tplan\t{PLAN}\t{PLAN}\nworker\tarchitect\tclaude\tAnthropic\tPRIVATE_MARKER\t0\t8\t27\t14\t0.0000007\tUSD\n"
        ),
    );
    let qa = write(
        &p,
        PLAN,
        &format!("qa-{QA}.tsv"),
        &format!("v1\tqa\t{QA}\t{SECOND}\nbegin\tworker\tqa\tcodex\nend\tok\t21\n"),
    );
    let render = || p.render(&["--lang", "en"], 0);
    let page = render();
    for s in [
        "2.000001 USD (2/2)",
        "OpenAI</th><td>2 (2/2)</td><td>3 (1/2)</td><td>1 (1/2)</td><td>— (0/2)",
        "Anthropic</th><td>0 (1/1)</td><td>8 (1/1)</td><td>27 (1/1)</td><td>14 (1/1)</td><td>— (0/1)",
        "Partial QA",
        "Invalid response. · 1",
    ] {
        assert!(page.contains(s), "{s}");
    }
    assert!(!page.contains("21 ms"));
    fs::remove_file(&qa).unwrap();
    write(&p, PLAN, "qa-invalid.tsv", "PRIVATE_MARKER");
    assert!(render().contains("Partial QA"));
    fs::remove_file(qa.parent().unwrap().join("qa-invalid.tsv")).unwrap();
    for i in 0..129 {
        write(
            &p,
            PLAN,
            &format!("qa-factory.{i:010}.tsv"),
            "PRIVATE_MARKER",
        );
    }
    let page = render();
    assert!(page.contains("Partial QA") && page.contains("1 task · 2 attempts</summary>"));
}

#[test]
fn zero_duration_skips_and_candidate_timings_remain_distinct() {
    let p = Project::new();
    fs::write(
        p.report(),
        "profile=Node\nbase_passed=3\nbase_satisfied=true\nstate=already_satisfied\n",
    )
    .unwrap();
    write(
        &p,
        ID,
        "stages-v1.tsv",
        &format!(
            "v1\trun\t{ID}\t-\nbegin\tbase\t-\t-\nend\tok\t0\nskip\tworkers\nskip\tcandidate\n"
        ),
    );
    let page = p.render(&["--lang", "en"], 0);
    assert!(page.contains("Run · Baseline</th><td>1/1</td><td>0 ms</td><td>0 ms"));
    assert!(!page.contains("Run · Candidate"));
    write(&p, SECOND, "report.txt", &format!("{BASE}state=failed\n"));
    write(
        &p,
        SECOND,
        "stages-v1.tsv",
        &format!("v1\trun\t{SECOND}\t-\nbegin\tcandidate\t-\t-\nend\tfailed\t40\n"),
    );
    let page = p.render(&["--lang", "en"], 0);
    assert!(page.contains("Unknown cause. · 1"));
    assert!(page.contains("Run · Candidate</th><td>1/1</td><td>40 ms</td><td>40 ms"));
}

#[test]
fn invalid_or_legacy_traces_keep_cards_without_counting_other_plans() {
    let p = Project::new();
    failed(&p, ID, 0, "0\t0\t0\t0\t0\tUSD");
    let dir = p.report().parent().unwrap().to_owned();
    let usage = dir.join(format!("usage-{ID}.tsv"));
    let render = || p.render(&["--lang", "en"], 0);
    let original = fs::read_to_string(&usage).unwrap();
    assert!(render().contains("0.00 USD (1/1)"));
    write(&p, SECOND, "pending.txt", "");
    assert!(render().contains("2 tasks · 2 attempts</summary>"));
    for bad in [
        original.replace("USD", "usd"),
        original.replace("USD", "EURO"),
        original.replace("USD", "<s>"),
        original.replace("\t0\tUSD", "\t.2\tUSD"),
        original.replace("\t0\tUSD", "\t-1\tUSD"),
    ] {
        fs::write(&usage, bad).unwrap();
        assert!(!render().contains(" USD (1/1)"));
    }
    fs::write(&usage, original.trim_end()).unwrap();
    assert!(!render().contains("0 (1/1)"));
    let outside = write(
        &p,
        SECOND,
        "stages-v1.tsv",
        &format!("v1\tplan\t{SECOND}\t{ID}\nbegin\tworker\tproduct\tcodex\nend\tok\t750\n"),
    );
    assert!(render().contains("2 tasks") && !render().contains("750 ms"));
    fs::write(
        &outside,
        format!("v1\trun\t{SECOND}\t-\nbegin\tworker\tproduct\tcodex\nend\tok\t750\n"),
    )
    .unwrap();
    assert!(render().contains("Run traces 2/2"));
    fs::write(&outside,format!("v1\trun\t{SECOND}\t-\nbegin\tbase\t-\t-\nend\tfailed\t31\nstop\ttimeout\nbegin\tworker\tengineer\tcodex\n")).unwrap();
    assert!(render().contains("Run traces 1/2"));
}
