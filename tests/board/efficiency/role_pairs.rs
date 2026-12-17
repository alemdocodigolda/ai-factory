use super::*;

const EN: &[&str] = &["--lang", "en"];
const DATE: u64 = 1_709_164_800_000;
const CASE: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn register(p: &Project, rows: &str) -> PathBuf {
    let source = queue::write(&p.0, rows);
    let path = source.with_file_name("role-pairs.tsv");
    fs::rename(source, &path).unwrap();
    path
}

fn witness(
    p: &Project,
    n: u64,
    issue: u64,
    role: &str,
    revised: bool,
    result: &str,
    change: Option<(&str, &str)>,
) -> String {
    let id = format!("factory.Work{n:06}");
    let key = format!("{n:064x}");
    let hash = "a".repeat(64);
    let version = if revised {
        "b".repeat(64)
    } else {
        hash.clone()
    };
    let (mut f, route, labels) = if matches!(role, "product" | "architect") {
        let mut f = preparation("plan", &id);
        f.report += &format!(
            "repository=PRIVATE/project\nissue={issue}\nbranch=main\nrevision={}\ngoal_sha256={hash}\n",
            "c".repeat(40)
        );
        (
            f,
            if role == "product" {
                "product\tplanner\tcodex\tOpenAI\t-"
            } else {
                "architect\tarchitect\tcodex\tOpenAI\t-"
            },
            vec!["product", "architect"],
        )
    } else {
        let mut f = Fixture::new("Rust", true);
        f.selection = f.selection.replace(SECOND, &id);
        f.stages = f.stages.replace(SECOND, &id);
        f.usage = f.usage.replace(SECOND, &id);
        f.report = f.report.replace("issue=17", &format!("issue={issue}"));
        (f, REVIEW, vec!["base", "engineer", "candidate", "reviewer"])
    };
    f.selection = f.selection.replace(
        &format!("assignment={route}\t{hash}\t{hash}"),
        &format!("assignment={route}\t{hash}\t{version}"),
    );
    if let Some((source, replacement)) = change {
        assert!(f.report.contains(source));
        f.report = f.report.replace(source, replacement);
    }
    f.save(p, &key);
    let project = write(
        &p.0.join("key"),
        p.0.canonicalize().unwrap().to_str().unwrap(),
    );
    let task = write(&p.0.join("key"), &format!("private/project#{issue}"));
    let trace = f
        .stages
        .lines()
        .next()
        .unwrap()
        .strip_prefix("v1\t")
        .unwrap();
    let mut seq = n * 20;
    let ms = DATE + n;
    let mut history = format!("v1\t{project}\t{task}\t{trace}\n{seq}\t{ms}\tstart\t-\n");
    for label in labels {
        seq += 1;
        history += &format!("{seq}\t{ms}\tbegin\t{label}\n");
        seq += 1;
        history += &format!("{seq}\t{ms}\tend\t{label}\n");
    }
    if matches!(role, "product" | "architect") {
        let output = write(&p.0.join("key"), &f.report);
        history += &format!("{}\t{ms}\toutput\t{output}\n", seq + 1);
    }
    let dir = p.0.join(".factory").join(id);
    write(
        &dir.join(format!("history-factory.Work{n:06}.tsv")),
        &history,
    );
    let checked = if result == "unknown" {
        "-".to_owned()
    } else {
        (ms + 1).to_string()
    };
    format!("{key}\t{version}\t{ms}\t{checked}\t{result}")
}

fn row(p: &Project, n: u64, role: &str, before: &str, after: &str) -> String {
    let a = witness(p, n * 2, n, role, false, before, None);
    let b = witness(p, n * 2 + 1, n, role, true, after, None);
    format!("reviewed\t{role}\t{CASE}\tCA-01\tmissed_requirement\t{a}\t{b}\n")
}

fn panel<'a>(page: &'a str, role: &str) -> &'a str {
    page.split_once(&format!(r#"<section data-role-pairs="{role}""#))
        .expect("role recurrence")
        .1
        .split_once("</section>")
        .unwrap()
        .0
}

#[test]
fn role_pairs_bind_a_reviewed_case_to_both_recorded_product_stages() {
    let p = Project::new();
    let row = row(&p, 11, "product", "repeat", "clean");
    let file = register(&p, &row);
    let saved = fs::read(&file).unwrap();
    let page = p.render(EN, 0);
    assert!(page.contains("Feedback log · No verifiable observations."));
    let product = panel(&page, "product");
    for expected in [
        "Product",
        "Operator-confirmed",
        "CA-01",
        "Missed requirement",
        "0123456789ab",
        "aaaaaaaaaaaa",
        "bbbbbbbbbbbb",
        "Before · 1/1",
        "Revised · 0/1",
        "Fewer recurrences · -1",
        "Recurred",
        "Checked without recurrence",
        "#11",
    ] {
        assert!(product.contains(expected), "{expected} {product}");
    }
    for n in [22, 23] {
        let id = format!("stage-factory.Work{n:06}-product");
        assert!(product.contains(&format!("aria-controls=\"{id}\"")));
        assert_eq!(page.matches(&format!("id=\"{id}\"")).count(), 1);
    }
    for hidden in [
        CASE,
        "PRIVATE",
        "role-pairs.tsv",
        &"b".repeat(64),
        &format!("{:064x}", 22),
    ] {
        assert!(!page.contains(hidden), "{hidden}");
    }
    assert_eq!(saved, fs::read(file).unwrap());
    assert!(
        !p.render(&["--run", ID], 0)
            .contains("<section data-role-pairs=")
    );
}

fn examples(p: &Project) -> String {
    let mut text = String::new();
    for n in 1..=8 {
        let outcome = if n <= 3 { "repeat" } else { "clean" };
        text += &row(p, n, "product", outcome, outcome);
    }
    for n in 11..=16 {
        let before = if n <= 12 { "repeat" } else { "clean" };
        let after = if n <= 13 { "clean" } else { "unknown" };
        text += &row(p, n, "reviewer", before, after);
    }
    text
}

#[test]
fn role_pairs_distinguish_unchanged_product_from_partial_review_and_four_absent_roles() {
    let p = Project::new();
    register(&p, &examples(&p));
    let page = p.render(EN, 0);
    let product = panel(&page, "product");
    let review = panel(&page, "reviewer");
    for expected in [
        "Before · 3/8",
        "Revised · 3/8",
        "Unchanged rate · +0",
        "Eligible 8",
    ] {
        assert!(product.contains(expected), "{expected}");
    }
    for expected in [
        "Before · 2/6",
        "Revised · 0/3",
        "Partial · Confirmed outcomes · 6/6 → 3/6",
        "Missing 3",
        "Missing check",
        "#16",
        "stage-factory.Work000033-reviewer",
    ] {
        assert!(review.contains(expected), "{expected}");
    }
    assert_eq!(product.matches("<button ").count(), 16);
    assert_eq!(review.matches("<button ").count(), 12);
    assert!(!review.contains("Fewer") && !review.contains("Unchanged"));
    assert!(!page.contains("data-role-pairs=\"qa\""));
    for role in ["architect", "engineer", "release", "security"] {
        let item = panel(&page, role);
        assert!(item.contains("Unavailable") && !item.contains("Operator-confirmed"));
        assert!(!item.contains("0/") && !item.contains("button"));
    }
    assert!(page.contains("data-role-result=\"reviewer\" data-days=\"30\""));
    assert!(page.contains("panel.hidden = panel.dataset.days !== days"));
}

fn changed(row: &str, index: usize, value: &str) -> String {
    let mut fields = row.trim_end().split('\t').collect::<Vec<_>>();
    fields[index] = value;
    fields.join("\t") + "\n"
}

#[test]
fn role_pairs_refuse_cross_role_foreign_unconfirmed_and_duplicate_evidence() {
    let p = Project::new();
    let line = row(&p, 11, "product", "repeat", "clean");
    let unavailable = || {
        let page = p.render(EN, 0);
        let product = panel(&page, "product");
        assert!(product.contains("Unavailable") && !product.contains("aria-controls"));
        assert!(!panel(&page, "reviewer").contains("aria-controls"));
        assert!(!page.contains("data-role-pairs=\"qa\""));
    };
    let other = Project::new();
    fs::copy(register(&other, &line), p.0.join(".factory/role-pairs.tsv")).unwrap();
    unavailable();
    let path = register(&p, &line);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    unavailable();
    for bad in [
        line.repeat(2),
        changed(&line, 0, "generated"),
        changed(&line, 1, "qa"),
        changed(&line, 1, "reviewer"),
        changed(&line, 2, "PRIVATE_MARKER"),
        changed(&line, 3, "PRIVATE_MARKER"),
        changed(&line, 4, "PRIVATE_MARKER"),
        changed(&line, 4, "useful_result"),
        changed(&line, 6, &"c".repeat(64)),
        changed(&line, 11, &"a".repeat(64)),
        changed(&line, 12, "-"),
        changed(&line, 12, &DATE.to_string()),
        changed(&line, 13, &DATE.to_string()),
        changed(&line, 13, "253402300799999"),
        changed(&line, 14, "PRIVATE_MARKER"),
        changed(&line, 14, "unknown"),
        changed(&line, 10, &format!("{:064x}", 22)),
    ] {
        register(&p, &bad);
        unavailable()
    }
    let file = register(&p, &line);
    fs::rename(&file, file.with_extension("hidden")).unwrap();
    symlink(file.with_extension("hidden"), &file).unwrap();
    unavailable();
}

#[test]
fn role_pairs_keep_missing_outcomes_unknown_and_block_changed_evaluation_conditions() {
    let p = Project::new();
    let text = row(&p, 11, "reviewer", "repeat", "unknown");
    register(&p, &text);
    let html = p.render(&[], 0);
    assert!(html.contains("Registo de feedback · Sem observações verificáveis."));
    let review = panel(&html, "reviewer");
    assert!(review.contains("Indisponível") && review.contains("Revista · —"));
    assert!(review.contains("Em falta 1") && !review.contains("Sem repetição"));
    let fixed = changed(&changed(&text, 13, &(DATE + 24).to_string()), 14, "clean");
    register(&p, &fixed);
    assert!(panel(&p.render(&[], 0), "reviewer").contains("Menos recorrências · -1"));
    let sel = p.0.join(format!(".factory/selection-{:064x}.tsv", 23));
    let original = fs::read_to_string(&sel).unwrap();
    for key in ["context_sha256", "checks_sha256", "environment_sha256"] {
        fs::write(
            &sel,
            original.replace(
                &format!("{key}={}", "a".repeat(64)),
                &format!("{key}={}", "f".repeat(64)),
            ),
        )
        .unwrap();
        assert!(panel(&p.render(EN, 0), "reviewer").contains("Unavailable"));
    }
    let a = "a".repeat(64);
    let b = "b".repeat(64);
    let f = "f".repeat(64);
    for (route, old, new) in [
        (BUILD, format!("{a}\t{a}"), format!("{a}\t{f}")),
        (REVIEW, format!("{a}\t{b}"), format!("{f}\t{b}")),
    ] {
        let changed = original.replace(&format!("{route}\t{old}"), &format!("{route}\t{new}"));
        assert_ne!(original, changed);
        fs::write(&sel, changed).unwrap();
        assert!(panel(&p.render(EN, 0), "reviewer").contains("Unavailable"));
    }
    fs::write(&sel, original).unwrap();
    let event =
        p.0.join(".factory/factory.Work000023/history-factory.Work000023.tsv");
    fs::remove_file(event).unwrap();
    assert!(panel(&p.render(EN, 0), "reviewer").contains("Unavailable"));
}

#[test]
fn role_pairs_require_the_same_task_and_order_and_preserve_unaffected_roles() {
    let p = Project::new();
    let review = row(&p, 1, "reviewer", "unknown", "clean");
    let a = witness(&p, 21, 11, "product", false, "repeat", None);
    let earlier = witness(&p, 20, 11, "product", true, "clean", None);
    let unrelated = witness(&p, 22, 12, "product", true, "clean", None);
    for invalid in [earlier, unrelated] {
        let rows = format!(
            "{review}reviewed\tproduct\t{CASE}\tCA-01\tmissed_requirement\t{a}\t{invalid}\n"
        );
        register(&p, &rows);
        let page = p.render(EN, 0);
        let product = panel(&page, "product");
        assert!(product.contains("Unavailable") && !product.contains("button"));
        let reviewer = panel(&page, "reviewer");
        for expected in ["Before · —", "Revised · 0/1", "Unavailable", "#1"] {
            assert!(reviewer.contains(expected), "{expected}");
        }
    }
}

#[test]
fn role_pairs_check_the_actual_patch_and_planning_criterion_used_by_the_role() {
    let patch = format!("patch_sha256={}", "a".repeat(64));
    let other = format!("patch_sha256={}", "b".repeat(64));
    for (role, from, to) in [
        ("architect", "criterion=PRIVATE", "criterion=OTHER"),
        ("reviewer", patch.as_str(), other.as_str()),
        ("reviewer", "patch_sha256=", "unverified="),
        (
            "reviewer",
            "patch_sha256=",
            "security_patch_sha256=unverified\npatch_sha256=",
        ),
    ] {
        let p = Project::new();
        let a = witness(&p, 2, 1, role, false, "repeat", None);
        let b = witness(&p, 3, 1, role, true, "clean", None);
        let changed = witness(&p, 4, 1, role, true, "clean", Some((from, to)));
        let record = |second: &str| {
            register(
                &p,
                &format!("reviewed\t{role}\t{CASE}\tCA-01\tmissed_requirement\t{a}\t{second}\n"),
            );
            let page = p.render(EN, 0);
            assert!(!page.contains("PRIVATE"));
            panel(&page, role).to_owned()
        };
        assert!(record(&b).contains("Revised · 0/1"), "{role}");
        assert!(record(&changed).contains("Unavailable"), "{role} {to}");
    }
}

#[test]
fn role_pairs_need_distinct_instructions_and_the_exact_stage_end() {
    let p = Project::new();
    let before = witness(&p, 22, 11, "reviewer", false, "repeat", None);
    let unchanged = witness(&p, 23, 11, "reviewer", false, "clean", None);
    let revised = witness(&p, 24, 11, "reviewer", true, "clean", None);
    let compare = |second: &str| {
        register(
            &p,
            &format!("reviewed\treviewer\t{CASE}\tCA-01\tmissed_requirement\t{before}\t{second}\n"),
        );
        panel(&p.render(EN, 0), "reviewer").to_owned()
    };
    assert!(compare(&unchanged).contains("Unavailable"));
    assert!(compare(&revised).contains("Revised · 0/1"));

    let base = p.0.join(".factory");
    let last = base.join("factory.Work000024/history-factory.Work000024.tsv");
    let early = DATE + 24;
    let end = early + 1;
    let events = fs::read_to_string(&last).unwrap().replace(
        &format!("{early}\tend\treviewer"),
        &format!("{end}\tend\treviewer"),
    );
    fs::write(&last, events).unwrap();
    assert!(compare(&revised).contains("Unavailable"));
    let confirmed = revised.replace(&early.to_string(), &end.to_string());
    assert!(compare(&confirmed).contains("Revised · 0/1"));

    // A collision between the first end and second start invalidates both attempts.
    let first = base.join("factory.Work000022/history-factory.Work000022.tsv");
    let events = fs::read_to_string(&first)
        .unwrap()
        .replace("\n448\t", "\n487\t");
    fs::write(&first, events).unwrap();
    assert!(compare(&confirmed).contains("Unavailable"));
}
