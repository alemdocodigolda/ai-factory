use super::*;

const SECOND: &str = "factory.Example124";
const PLAN: &str = "factory.PlanRun001";
const QA: &str = "factory.TestRun001";

fn write(p: &Project, id: &str, name: &str, text: &str) -> PathBuf {
    let dir = p.0.join(".factory").join(id);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, text).unwrap();
    path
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
