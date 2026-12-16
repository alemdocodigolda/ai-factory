use super::{
    ID, Project,
    approvals::{decide, period, today},
    efficiency, inbox,
    metrics::write,
};
use std::fs;

const EN: &[&str] = &["--lang", "en"];

struct Fixture {
    project: Project,
    template: String,
    owner: String,
}

impl Fixture {
    fn new() -> Self {
        let project = Project::new();
        inbox::proposal(&project);
        let template = fs::read_to_string(project.report()).unwrap();
        let owner = efficiency::write(
            &project.0.join("key"),
            project.0.canonicalize().unwrap().to_str().unwrap(),
        );
        Self {
            project,
            template,
            owner,
        }
    }

    fn proposal(&self, issue: u64, seq: u64, days: u64, choice: &str) -> String {
        let p = &self.project;
        let id = if seq == 1 {
            ID.to_string()
        } else {
            format!("factory.Run{seq:07}")
        };
        let start = 1_709_164_800_000 + seq * 100;
        // Every retry changes the stated goal. The repository and issue stay the same.
        let text = self
            .template
            .replace("issue=4", &format!("issue={issue}"))
            .replace("1709164800123", &(start + 90).to_string())
            .replace(
                &format!("goal_sha256={}", "d".repeat(64)),
                &format!("goal_sha256={seq:064x}"),
            );
        if choice == "pending" {
            write(p, &id, "report.txt", &text);
        } else {
            decide(p, &id, &text, choice, Some(today() - days * 86_400_000 + 5));
        }
        let task = efficiency::write(&p.0.join("key"), &format!("private_marker/tool#{issue}"));
        let header = format!("run\t{id}\t-\n");
        let mut stages = format!("v1\t{header}");
        let mut events = format!(
            "v1\t{}\t{task}\t{header}{}\t{start}\tstart\t-\n",
            self.owner,
            seq * 10
        );
        let mut step = seq * 10;
        for (stage, label) in [
            ("base\t-\t-", "base"),
            ("worker\tengineer\tcodex", "engineer"),
            ("candidate\t-\t-", "candidate"),
            ("worker\treviewer\tclaude", "reviewer"),
        ] {
            stages += &format!("begin\t{stage}\nend\tok\t1\n");
            for action in ["begin", "end"] {
                step += 1;
                events += &format!("{step}\t{start}\t{action}\t{label}\n");
            }
        }
        write(p, &id, "stages-v1.tsv", &stages);
        write(p, &id, &format!("history-{id}.tsv"), &events);
        id
    }
}

fn results(page: &str, days: usize) -> &str {
    period(page, days)
        .split_once(r#"<div class="first-pass">"#)
        .expect("first-proposal metric")
        .1
        .split_once("</p></div>")
        .expect("first-proposal exclusions")
        .0
}

#[test]
fn first_proposal_uses_initial_decisions_with_one_link_each() {
    let f = Fixture::new();
    let mut ids = Vec::new();
    for (n, choice) in [
        "approve", "approve", "approve", "changes", "decline", "approve", "approve", "changes",
        "decline", "decline",
    ]
    .iter()
    .enumerate()
    {
        let issue = n as u64 + 1;
        ids.push(f.proposal(issue, issue, if issue <= 5 { 4 } else { 10 }, choice));
    }
    let retry = f.proposal(4, 11, 2, "approve");
    f.proposal(11, 12, 2, "pending");
    write(
        &f.project,
        "factory.Failed0001",
        "report.txt",
        "profile=Rust\nrepository=PRIVATE_MARKER/tool\nissue=12\nstate=failed\n",
    );
    let page = f.project.render(EN, 0);
    assert!(page.contains("Pending decisions <b>1</b>"));
    let week = results(&page, 7);
    assert!(week.contains("First-proposal approval"));
    assert!(week.contains("3/5 · 60%"));
    assert!(week.contains("2/5 · 40%"));
    assert!(week.contains("+20 percentage points"));
    assert!(week.contains("Without a decision · 1"));
    assert!(week.contains("Without a proposal · 1"));
    assert_eq!(week.matches("data-first-day").count(), 14);
    for id in ids {
        assert_eq!(
            week.matches(&format!("aria-controls=\"decision-{id}\""))
                .count(),
            1
        );
        assert!(page.contains(&format!("id=\"decision-{id}\"")));
    }
    assert!(!week.contains(&retry));
    let month = results(&page, 30);
    assert!(month.contains("5/10 · 50%"));
    assert_eq!(month.matches("data-first-day").count(), 60);
    assert!(month.contains("Change unavailable"));
    assert_eq!(page, f.project.render(EN, 0));
    assert!(
        !f.project
            .render(&["--run", ID, "--lang", "en"], 0)
            .contains("First-proposal approval")
    );
}

#[test]
fn first_proposal_keeps_earlier_scope_and_never_promotes_a_retry() {
    let f = Fixture::new();
    let old = f.proposal(4, 1, 18, "changes");
    let retry = f.proposal(4, 2, 2, "approve");
    let pending = f.proposal(5, 3, 12, "pending");
    let later = f.proposal(5, 4, 3, "approve");
    let page = f.project.render(&[], 0);
    let week = results(&page, 7);
    assert!(week.contains("Aprovação da primeira proposta"));
    assert!(week.contains("Sem decisões"));
    assert!(week.contains("Variação indisponível"));
    assert!(!week.contains('%'));
    assert!(!week.contains(&old));
    let month = results(&page, 30);
    assert!(month.contains("0/1 · 0%"));
    assert!(month.contains(&old));
    for id in [retry, pending, later] {
        assert!(!month.contains(&id));
    }
    assert!(month.contains("Sem decisão · 1"));
}

#[test]
fn first_proposal_excludes_unordered_and_contradictory_evidence() {
    let f = Fixture::new();
    let lost = f.proposal(1, 1, 10, "changes");
    write(
        &f.project,
        &lost,
        &format!("history-{lost}.tsv"),
        "PRIVATE_MARKER",
    );
    let retry = f.proposal(1, 2, 1, "approve");
    let conflict = f.proposal(2, 3, 3, "approve");
    let file = f
        .project
        .0
        .join(".factory")
        .join(&conflict)
        .join("decision.txt");
    let body = fs::read_to_string(&file).unwrap();
    fs::write(
        file,
        format!("{body}{}", body.replace("approve", "decline")),
    )
    .unwrap();
    f.proposal(3, 4, 3, "approve");
    f.proposal(4, 5, 12, "decline");
    let page = f.project.render(EN, 0);
    let week = results(&page, 7);
    assert!(week.contains("Unverified history · 2"));
    assert!(week.contains("1/1 · 100%"));
    assert!(week.contains("0/1 · 0%"));
    assert!(week.contains("Change unavailable"));
    assert!(!week.contains("percentage points"));
    for id in [lost, retry, conflict] {
        assert!(!week.contains(&id));
    }
}

#[test]
fn first_proposal_rounds_the_change_after_grouping_decisions_by_their_utc_day() {
    let f = Fixture::new();
    for (n, date, choice) in [
        (1, 5, "approve"),
        (2, 5, "decline"),
        (3, 3, "approve"),
        (4, 9, "decline"),
        (5, 9, "changes"),
        (6, 12, "approve"),
    ] {
        f.proposal(n, n, date, choice);
    }
    let page = f.project.render(&[], 0);
    let week = results(&page, 7);
    for marker in [
        "2/3 · 66,7%",
        "1/3 · 33,3%",
        "+33,3 pontos percentuais",
        "1/2 · 50%",
        "0/2 · 0%",
    ] {
        assert!(week.contains(marker), "missing {marker}");
    }
    assert!(week.contains("Alterações pedidas"));
    f.proposal(7, 7, 10, "approve");
    f.proposal(8, 8, 2, "changes");
    let page = f.project.render(EN, 0);
    let equal = results(&page, 7);
    assert!(equal.contains("0 percentage points"));
    assert!(!equal.contains("+0 percentage points"));
    f.proposal(9, 9, 10, "approve");
    assert!(results(&f.project.render(EN, 0), 7).contains("-10 percentage points"));
}

#[test]
fn first_proposal_keeps_a_verified_first_result_after_a_later_rejection() {
    let f = Fixture::new();
    let later = f.proposal(1, 2, 2, "decline");
    let first = f.proposal(1, 1, 3, "approve");
    write(
        &f.project,
        "factory.Failed0001",
        "report.txt",
        "profile=Rust\nrepository=PRIVATE_MARKER/tool\nissue=1\nstate=failed\n",
    );
    let page = f.project.render(EN, 0);
    let week = results(&page, 7);
    assert!(week.contains("1/1 · 100%"));
    assert!(week.contains(&first));
    assert!(!week.contains(&later));
    assert!(week.contains("Without a proposal · 0"));
    assert!(week.contains("Unverified history · 0"));
}

#[test]
fn role_outcomes_use_the_same_first_decision_even_after_retries() {
    let f = Fixture::new();
    for (n, choice) in ["approve", "approve", "approve", "decline", "changes"]
        .iter()
        .enumerate()
    {
        let i = n as u64 + 1;
        f.proposal(i, i, 1, choice);
    }
    f.proposal(5, 6, 1, "approve");
    f.proposal(6, 7, 1, "pending");
    let page = f.project.render(EN, 0);
    assert!(results(&page, 7).contains("3/5 · 60%"));
    let role = page
        .split_once(r#"data-role-result="engineer" data-days="7""#)
        .unwrap()
        .1
        .split_once("</div>")
        .unwrap()
        .0;
    assert!(role.contains("3/5 · 60%"));
    assert!(role.contains("Without a decision · 1"));
}
