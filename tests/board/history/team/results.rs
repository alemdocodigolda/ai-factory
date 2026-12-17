use super::super::super::{approvals::decide, inbox, queue};
use super::*;
use std::os::unix::fs::MetadataExt;

const EN: &[&str] = &["--lang", "en"];

fn result<'a>(page: &'a str, role: &str, days: usize) -> &'a str {
    team(page)
        .split_once(&format!(r#"data-role-result="{role}" data-days="{days}""#))
        .expect("role outcome")
        .1
        .split_once("</div>")
        .unwrap()
        .0
}

fn register(p: &Project, text: &str) -> PathBuf {
    let path = queue::write(&p.0, text);
    let out = path.with_file_name("outcomes.tsv");
    fs::rename(path, &out).unwrap();
    out
}

fn evidence(p: &Project, id: &str) -> String {
    let path = p.0.join(".factory").join(id);
    let history = fs::read_to_string(path.join(format!("history-{id}.tsv"))).unwrap();
    efficiency::write(&p.0.join("key"), &history)
}

#[test]
fn role_outcomes_reconcile_twenty_defects_and_all_reviewed_units_without_duplicates() {
    let p = Project::new();
    let roles = [
        "product",
        "architect",
        "qa",
        "security",
        "reviewer",
        "release",
    ];
    let rows = roles.map(|r| (r, r, "codex", Some(8)));
    let id = run(&p, 11, today() - 2 * DAY, &rows);
    let hash = evidence(&p, &id);
    let mut cases = String::new();
    for role in ["product", "architect", "qa", "security", "reviewer"] {
        let n = if role == "qa" { 20 } else { 2 };
        for i in 1..=n {
            let outcome = if i <= if role == "qa" { 18 } else { 1 } {
                "yes"
            } else {
                "no"
            };
            cases += &format!("reviewed\t{role}\t{i:064x}\t{id}\t{hash}\t{outcome}\n");
        }
    }
    let file = register(&p, &cases.repeat(2));
    let bytes = fs::read(&file).unwrap();
    let page = p.render(EN, 0);
    assert_eq!(page, p.render(EN, 0));
    assert_eq!(bytes, fs::read(file).unwrap());
    assert_eq!(team(&page).matches("data-role-result=").count(), 14);
    assert!(
        !page.contains("querySelectorAll('[data-outcome]')"),
        "date changes must leave history steps visible"
    );
    for role in roles {
        let panel = result(&page, role, 7);
        if role == "release" {
            assert!(panel.contains("Unavailable") && panel.contains("draft"));
        } else if role == "qa" {
            assert!(panel.contains("18/20 · 90%") && panel.contains("Missing · 0"));
        } else {
            assert!(panel.contains("1/2 · 50%"), "{role} {panel}");
        }
        assert!(!panel.contains(&hash));
    }
    let pt = p.render(&[], 0);
    assert!(result(&pt, "qa", 30).contains("18/20 · 90%"));
    assert!(result(&pt, "product", 7).contains("sem esclarecimento"));
    assert!(result(&pt, "architect", 7).contains("sem alterações"));
    assert!(result(&pt, "reviewer", 7).contains("antes da aprovação"));
}

#[test]
fn role_outcomes_keep_incomplete_conflicting_and_unverified_records_unavailable() {
    let p = Project::new();
    let id = run(
        &p,
        4,
        today() - 8 * DAY,
        &[("qa", "test", "codex", Some(2))],
    );
    let hash = evidence(&p, &id);
    let row = format!("reviewed\tqa\t{:064x}\t{id}\t{hash}\tyes\n", 13);
    let missing = || assert!(result(&p.render(EN, 0), "qa", 30).contains("Unavailable"));
    missing();
    for bad in [
        row.replace("reviewed", "generated"),
        row.replace(&hash, &"c".repeat(64)),
        row.replace("yes", "unknown"),
        format!("{row}{}", row.replace("yes", "no")),
        row.replace("qa", "product"),
        row.replace("yes", "PRIVATE_MARKER"),
        row.replace(&id, "factory.Invalid001"),
    ] {
        register(&p, &bad);
        missing();
    }
    let other = Project::new();
    let foreign = register(&other, &row);
    let file = register(&p, &row);
    fs::copy(foreign, file).unwrap();
    missing();
    register(&p, &row);
    let page = p.render(EN, 0);
    assert!(result(&page, "qa", 7).contains("Unavailable"));
    assert!(result(&page, "qa", 30).contains("1/1 · 100%"));
    let mut gap = row.clone();
    gap += &format!("reviewed\tqa\t{:064x}\t{id}\t{hash}\tunknown\n", 14);
    register(&p, &gap);
    let page = p.render(EN, 0);
    assert!(result(&page, "qa", 30).contains("Missing · 1"));
    assert!(result(&page, "qa", 30).contains("Unavailable"));
}

#[test]
fn role_outcomes_require_a_confirmed_draft_and_count_authorised_failures() {
    let p = Project::new();
    inbox::proposal(&p);
    let text = fs::read_to_string(p.report())
        .unwrap()
        .replace("PRIVATE_MARKER/tool", "demo/tool")
        .replace("file=src/lib.rs", "file=src/PRIVATE_MARKER.rs");
    let when = today() - 2 * DAY;
    decide(&p, ID, &text, "approve", Some(when));
    let second = "factory.Failed0001";
    let other = text.replace("issue=4", "issue=7");
    decide(&p, second, &other, "approve", Some(when));
    let digest = efficiency::write(&p.0.join("key"), &other);
    let row = format!("delivery\t{second}\t{digest}\t{}\tno-draft\n", when + 100);
    register(&p, &row.repeat(2));
    let page = p.render(EN, 0);
    assert!(result(&page, "release", 7).contains("0/1 · 0%"));
    let project = efficiency::write(
        &p.0.join("key"),
        p.0.canonicalize().unwrap().to_str().unwrap(),
    );
    let dir = p.report().parent().unwrap().metadata().unwrap();
    let proof = efficiency::write(
        &p.0.join("key"),
        &format!(
            "{} {} {ID} review push {project}\n{text}",
            dir.dev(),
            dir.ino()
        ),
    );
    let push = format!("v1\tpush\t{proof}\n");
    write(&p, ID, "delivery.tsv", &push);
    let panel = p.render(EN, 0);
    assert!(result(&panel, "release", 7).contains("Unavailable"));
    let draft = format!("draft\t13\t{}", when + 120);
    let sha = efficiency::write(&p.0.join("key"), &format!("{push}{draft}"));
    write(&p, ID, "delivery.tsv", &format!("{push}{draft}\t{sha}\n"));
    let page = p.render(EN, 0);
    assert!(result(&page, "release", 7).contains("1/2 · 50%"));
    assert!(result(&page, "release", 7).contains("PR #13"));
    assert!(result(&page, "release", 7).contains("href=\"https://github.com/demo/tool/pull/13\""));
    assert!(!result(&page, "release", 7).contains("PRIVATE_MARKER"));
}

#[test]
fn role_outcomes_reconcile_qa_retries_and_separate_review_from_delivery() {
    let f = Fixture::new();
    let date = today() - DAY;
    let trace = |id: &str| {
        let path =
            f.p.0
                .join(".factory")
                .join(PLAN)
                .join(format!("history-{id}.tsv"));
        let events = fs::read_to_string(&path)
            .unwrap()
            .replace(&CLOCK.to_string(), &date.to_string());
        fs::write(&path, &events).unwrap();
        efficiency::write(&f.p.0.join("key"), &events)
    };
    trace(PLAN);
    let stopped = trace(QA);
    let hash = trace(RETRY);
    let valid = format!("reviewed\tqa\t{:064x}\t{RETRY}\t{hash}\tyes\n", 1);
    register(&f.p, &valid);
    let page = f.p.render(EN, 0);
    let score = result(&page, "qa", 7);
    let absent = result(&page, "security", 7);
    assert!(absent.contains("<b>Unavailable</b>") && absent.contains("Missing · —"));
    assert!(!absent.contains("0/0"));
    assert!(score.starts_with("><strong>") && result(&page, "qa", 30).starts_with(" hidden>"));
    assert!(score.contains("1/1 · 100%") && score.contains("Reviewed observations per case."));
    assert!(result(&page, "release", 7).contains("A recommendation cannot confirm a draft."));
    assert!(!page.contains("Outcome records to verify in this project"));
    for bad in [
        format!("reviewed\tqa\t{:064x}\t{QA}\t{stopped}\tyes\n", 2),
        format!("reviewed\trelease\t{:064x}\t{RETRY}\t{hash}\tyes\n", 2),
        "draft\tPRIVATE_MARKER\n".into(),
        "delivery\tfactory.NoSuch0001\t-\t12\tno-draft\n".into(),
    ] {
        register(&f.p, &format!("{valid}{bad}"));
        let page = f.p.render(EN, 0);
        assert!(page.contains("Outcome records to verify in this project · 1"));
        assert!(result(&page, "qa", 7).contains("Unavailable"));
    }
}

#[test]
fn role_outcomes_follow_stage_start_across_midnight_and_do_not_promote_a_later_attempt() {
    let p = Project::new();
    let now = today();
    let roles = [("qa", "worker", "codex", Some(5000))];
    let id = run(&p, 11, now - 3000, &roles);
    let folder = p.0.join(".factory").join(&id);
    let history = folder.join(format!("history-{id}.tsv"));
    let text = fs::read_to_string(&history).unwrap().replace(
        &format!("{}\tend\tqa", now - 3000),
        &format!("{}\tend\tqa", now + 2000),
    );
    fs::write(history, text).unwrap();
    let hash = evidence(&p, &id);
    let key = "d".repeat(64);
    let row = format!("reviewed\tqa\t{key}\t{id}\t{hash}\tyes\n");
    register(&p, &row);
    assert!(result(&p.render(EN, 0), "qa", 7).contains("1/1 · 100%"));
    let later = run(&p, 12, now, &roles);
    let folder = p.0.join(".factory").join(&later);
    for filename in ["report.txt".to_owned(), format!("history-{later}.tsv")] {
        let file = folder.join(filename);
        let text = fs::read_to_string(&file)
            .unwrap()
            .replace("issue=12", "issue=11")
            .replace(
                &efficiency::write(&p.0.join("key"), "demo/kit#12"),
                &efficiency::write(&p.0.join("key"), "demo/kit#11"),
            );
        fs::write(file, text).unwrap();
    }
    let next = evidence(&p, &later);
    register(
        &p,
        &format!("reviewed\tqa\t{key}\t{later}\t{next}\tyes\n{row}"),
    );
    let page = p.render(EN, 0);
    assert!(result(&page, "qa", 7).contains("1/1 · 100%"));
    assert!(!page.contains("Outcome records to verify"));
}

#[test]
fn role_outcomes_delivery_failure_requires_the_exact_report_and_a_possible_date() {
    let p = Project::new();
    inbox::proposal(&p);
    let at = today() - DAY;
    let text = fs::read_to_string(p.report())
        .unwrap()
        .replace(&CLOCK.to_string(), &at.to_string());
    fs::write(p.report(), &text).unwrap();
    let sha = efficiency::write(&p.0.join("key"), &text);
    register(&p, &format!("delivery\t{ID}\t{sha}\t{at}\tno-draft\n"));
    assert!(result(&p.render(EN, 0), "release", 7).contains("0/1 · 0%"));
    decide(&p, ID, &text, "approve", Some(at));
    let row = |ms| format!("delivery\t{ID}\t{sha}\t{ms}\tno-draft\n");
    register(&p, &row(at));
    assert!(result(&p.render(EN, 0), "release", 7).contains("0/1 · 0%"));
    for invalid in [
        row(at - 1),
        row(at).replace(&sha, &"a".repeat(64)),
        row(at) + &row(at + 1),
    ] {
        register(&p, &invalid);
        assert!(
            p.render(EN, 0)
                .contains("Outcome records to verify in this project · 1")
        );
    }
    decide(&p, ID, &text, "approve", Some(at + 100));
    register(&p, &row(at));
    assert!(
        p.render(EN, 0)
            .contains("Outcome records to verify in this project · 1"),
        "delivery before approval"
    );
    decide(&p, ID, &text, "approve", Some(at - 1));
    register(&p, &row(at));
    assert!(
        p.render(EN, 0)
            .contains("Outcome records to verify in this project · 1"),
        "approval before proposal"
    );
    decide(&p, ID, &text, "decline", Some(at));
    register(&p, &row(at));
    assert!(
        p.render(EN, 0)
            .contains("Outcome records to verify in this project · 1")
    );
}
