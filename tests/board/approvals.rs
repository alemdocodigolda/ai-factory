use super::{BASE, ID, Project, efficiency, inbox, metrics::write};
use std::{fs, os::unix::fs::MetadataExt, time::SystemTime};

const DAY: u64 = 86_400_000;
const EN: &[&str] = &["--lang", "en"];

fn today() -> u64 {
    SystemTime::UNIX_EPOCH.elapsed().unwrap().as_secs() / 86400 * DAY
}

fn decide(p: &Project, id: &str, text: &str, choice: &str, ms: Option<u64>) {
    let path = write(p, id, "report.txt", text);
    let dir = path.parent().unwrap().metadata().unwrap();
    let proof = |action: &str| {
        efficiency::write(
            &p.0.join("key"),
            &format!("{} {} {id} review {action}\n{text}", dir.dev(), dir.ino()),
        )
    };
    write(
        p,
        id,
        "decision.txt",
        &format!("{id} review {choice} {}\n", proof(choice)),
    );
    if let Some(ms) = ms {
        let hash = proof(&format!("time {choice} {ms}"));
        write(p, id, "decision-time.tsv", &format!("v1\t{ms}\t{hash}\n"));
    }
}

fn period(page: &str, days: usize) -> &str {
    page.split_once(&format!("<section data-period=\"{days}\""))
        .unwrap()
        .1
        .split_once("</section>")
        .unwrap()
        .0
}

#[test]
fn first_approval_counts_once_and_links_to_the_exact_decision() {
    let p = Project::new();
    inbox::proposal(&p);
    let report = fs::read_to_string(p.report()).unwrap();
    let now = today();
    // Two repositories, same issue number. The first approval of #4 predates its retry.
    decide(&p, ID, &report, "approve", Some(now - 5 * DAY));
    decide(
        &p,
        "factory.Repeat0001",
        &report.replace("/tool", "/TOOL"),
        "approve",
        Some(now - 2 * DAY),
    );
    decide(
        &p,
        "factory.Second0001",
        &report.replace("/tool", "/other"),
        "approve",
        Some(now - 2 * DAY),
    );
    write(
        &p,
        "factory.Failed0001",
        "report.txt",
        &format!("repository=PRIVATE_MARKER/tool\nissue=4\n{BASE}state=failed\n"),
    );
    let issue = |n| report.replace("issue=4", &format!("issue={n}"));
    decide(
        &p,
        "factory.Before0001",
        &issue(5),
        "approve",
        Some(now - 9 * DAY),
    );
    decide(
        &p,
        "factory.Again00001",
        &issue(5),
        "approve",
        Some(now - 2 * DAY),
    );
    decide(
        &p,
        "factory.Refuse0001",
        &issue(6),
        "decline",
        Some(now - 2 * DAY),
    );
    write(&p, "factory.Waiting001", "report.txt", &issue(7));
    write(
        &p,
        "factory.Done000001",
        "report.txt",
        "repository=PRIVATE_MARKER/tool\nissue=8\nprofile=Rust\nbase_passed=5\nbase_satisfied=true\nstate=already_satisfied\n",
    );
    let trial = p.0.join("target/replays/factory.Trial00001");
    fs::create_dir_all(&trial).unwrap();
    fs::write(
        trial.join("attempt.txt"),
        "mode=trial\nreview=approved\nPRIVATE_MARKER",
    )
    .unwrap();
    let page = p.render(EN, 0);
    assert!(page.contains("Human-approved tasks"));
    assert!(page.contains(r#"<select id="period"><option value="7">7 days</option><option value="30">30 days</option>"#));
    assert!(page.contains(r#"<section data-period="7" style="--days:7">"#));
    assert!(page.contains(r#"<section data-period="30" style="--days:30" hidden>"#));
    assert!(page.contains("Pending decisions <b>1</b>"));
    let week = period(&page, 7);
    assert!(week.contains("data-count=\"2\""));
    assert!(week.contains("data-previous=\"1\""));
    assert!(week.contains("Change <b>+1</b>"));
    assert!(page.contains("Coverage · 4/4"));
    for id in [ID, "factory.Second0001", "factory.Before0001"] {
        assert_eq!(
            week.matches(&format!("aria-controls=\"decision-{id}\""))
                .count(),
            1
        );
        assert!(page.contains(&format!("id=\"decision-{id}\"")));
    }
    assert_eq!(week.matches("aria-controls=\"decision-").count(), 3);
    assert_eq!(week.matches("data-value=\"1\"").count(), 3);
    assert_eq!(week.matches("data-value=\"0\"").count(), 11);
    let month = period(&page, 30);
    assert!(month.contains("data-count=\"3\""));
    assert!(month.contains("data-previous=\"0\""));
    assert_eq!(month.matches("data-value=").count(), 60);
    assert_eq!(month.matches("data-value=\"1\"").count(), 3);
    assert_eq!(page, p.render(EN, 0));
    assert!(
        !p.render(&["--run", ID, "--lang", "en"], 0)
            .contains("Human-approved tasks")
    );
}

#[test]
fn approvals_distinguish_unknown_from_zero_and_recompute_after_refresh() {
    let p = Project::new();
    inbox::proposal(&p);
    let text = fs::read_to_string(p.report()).unwrap();
    let page = p.render(EN, 0);
    assert!(page.contains("No usable decisions"));
    assert!(!page.contains("data-count="));
    decide(&p, ID, &text, "changes", Some(today() - 3 * DAY));
    let zero = p.render(&[], 0);
    assert!(zero.contains("Tarefas aprovadas por uma pessoa"));
    assert!(zero.contains("Cobertura · 1/1"));
    assert!(period(&zero, 7).contains("data-count=\"0\""));
    assert_eq!(period(&zero, 7).matches("data-value=\"0\"").count(), 14);
    decide(
        &p,
        "factory.NewRun0001",
        &text,
        "approve",
        Some(today() - 2 * DAY),
    );
    let one = p.render(EN, 0);
    assert_eq!(period(&one, 7).matches("data-value=\"1\"").count(), 1);
    assert!(period(&one, 7).contains("data-count=\"1\""));
    decide(&p, "factory.NoDate0001", &text, "approve", None);
    let missing = p.render(EN, 0);
    assert!(missing.contains("No usable decisions"));
    assert!(missing.contains("Coverage · 0/1"));
    assert!(!missing.contains("data-count="));
}

#[test]
fn approvals_withhold_change_for_conflicting_and_incomplete_records() {
    let p = Project::new();
    inbox::proposal(&p);
    let text = fs::read_to_string(p.report()).unwrap();
    decide(&p, ID, &text, "approve", Some(today() - 4 * DAY));
    let issue = |n| text.replace("issue=4", &format!("issue={n}"));
    decide(
        &p,
        "factory.Before0001",
        &issue(5),
        "approve",
        Some(1709164800122),
    );
    decide(
        &p,
        "factory.Future0001",
        &issue(6),
        "approve",
        Some(today() + 2 * DAY),
    );
    write(
        &p,
        "factory.Partial001",
        "report.txt",
        &issue(7).replace("patch_sha256=", "lost="),
    );
    write(&p, "factory.Invalid001", "report.txt", &issue(8));
    write(&p, "factory.Invalid001", "decision.txt", "PRIVATE_MARKER");
    let page = p.render(EN, 0);
    assert!(page.contains("Coverage · 1/5"));
    assert!(page.contains("Incomplete history"));
    for days in [7, 30] {
        let panel = period(&page, days);
        assert!(panel.contains("data-count=\"1\""));
        assert!(!panel.contains("Change <b>"));
        assert_eq!(panel.matches("data-value=\"1\"").count(), 1);
    }
}

#[test]
fn approvals_do_not_compare_if_a_decision_or_its_report_is_lost() {
    let p = Project::new();
    inbox::proposal(&p);
    let text = fs::read_to_string(p.report()).unwrap();
    decide(&p, ID, &text, "approve", Some(today() - 3 * DAY));
    write(&p, "factory.NoData0001", "decision.txt", "PRIVATE_MARKER");
    write(
        &p,
        "factory.Lost000001",
        "decision-time.tsv",
        "PRIVATE_MARKER",
    );
    write(
        &p,
        "factory.Lost000001",
        "report.txt",
        &text.replace("issue=4", "issue=5"),
    );
    let page = p.render(EN, 0);
    assert!(page.contains("Coverage · 1/3"));
    assert!(page.contains("Incomplete history"));
    assert!(!page.contains("Change <b>"));
}

#[test]
fn approvals_scale_both_charts_together_and_ignore_another_project() {
    let p = Project::new();
    inbox::proposal(&p);
    let text = fs::read_to_string(p.report()).unwrap();
    let issue = |n| text.replace("issue=4", &format!("issue={n}"));
    let now = today();
    decide(&p, ID, &text, "approve", Some(now - 4 * DAY));
    decide(
        &p,
        "factory.Second0001",
        &issue(5),
        "approve",
        Some(now - 4 * DAY),
    );
    decide(
        &p,
        "factory.Before0001",
        &issue(6),
        "approve",
        Some(now - 9 * DAY),
    );
    decide(
        &p,
        "factory.Epoch00001",
        &issue(7).replace("proposal_ready_utc_ms=1709164800123\n", ""),
        "approve",
        Some(0),
    );
    let page = p.render(EN, 0);
    assert!(page.contains("Coverage · 4/4"));
    let week = period(&page, 7);
    assert!(week.contains(r#"<b>2</b><i style="height:50px">"#));
    assert!(week.contains(r#"<b>1</b><i style="height:25px">"#));
    assert_eq!(week.matches("View decisions").count(), 2);
    let other = Project::new();
    inbox::proposal(&other);
    decide(&other, ID, &text, "decline", Some(now - 4 * DAY));
    let other_page = other.render(EN, 0);
    assert!(other_page.contains("Coverage · 1/1"));
    assert!(period(&other_page, 7).contains(r#"data-count="0""#));
    assert!(!other_page.contains("View decisions"));
}

#[path = "approvals/active.rs"]
mod active;
