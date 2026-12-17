use super::*;
use std::time::SystemTime;

const DAY: u64 = 86_400_000;

fn today() -> u64 {
    SystemTime::UNIX_EPOCH.elapsed().unwrap().as_secs() / 86400 * DAY
}

fn team(page: &str) -> &str {
    page.split_once(r#"<div id="team" role="tabpanel""#)
        .expect("project Team panel")
        .1
        .split_once(r#"<div id="production""#)
        .unwrap()
        .0
}

fn window(page: &str, days: usize) -> &str {
    team(page)
        .split_once(&format!(r#"<section data-period="{days}""#))
        .unwrap()
        .1
        .split_once("</section>")
        .unwrap()
        .0
}

fn run(p: &Project, n: u64, date: u64, roles: &[(&str, &str, &str, Option<u64>)]) -> String {
    let id = format!("factory.Job{n:07}");
    let project = efficiency::write(
        &p.0.join("key"),
        p.0.canonicalize().unwrap().to_str().unwrap(),
    );
    let task = efficiency::write(&p.0.join("key"), &format!("demo/kit#{n}"));
    let mut report = format!("profile=Rust\nrepository=demo/kit\nissue={n}\n");
    let mut stages = format!("v1\trun\t{id}\t-\nbegin\tbase\t-\t-\nend\tok\t2\n");
    let mut history = format!("v1\t{project}\t{task}\trun\t{id}\t-\n");
    let mut seq = n * 20;
    let mut event = |name: &str, role: &str| {
        history += &format!("{seq}\t{date}\t{name}\t{role}\n");
        seq += 1;
    };
    event("start", "-");
    event("begin", "base");
    event("end", "base");
    for &(role, name, adapter, ms) in roles {
        let provider = if adapter == "codex" {
            "OpenAI"
        } else {
            "Anthropic"
        };
        report += &format!("{role}={name} {adapter} {provider}\ndispatch={role}\n");
        stages += &format!("begin\tworker\t{role}\t{adapter}\n");
        event("begin", role);
        if let Some(ms) = ms {
            stages += &format!("end\tok\t{ms}\n");
            event("end", role);
        }
    }
    write(p, &id, "report.txt", &report);
    write(p, &id, "stages-v1.tsv", &stages);
    write(p, &id, &format!("history-{id}.tsv"), &history);
    id
}

#[test]
fn observed_workers_stay_separate_from_defaults_and_missing_evidence() {
    let p = Project::new();
    let first = run(
        &p,
        11,
        CLOCK,
        &[
            ("engineer", "dev9", "claude", Some(6)),
            ("reviewer", "judge", "codex", None),
        ],
    );
    let second = run(&p, 12, CLOCK - 1, &[("engineer", "peer-b", "codex", None)]);
    fs::write(p.report(), BASE).unwrap();
    let page = p.render(&["--lang", "en"], 0);
    let list = team(&page);
    assert_eq!(list.matches("data-role=").count(), 7);
    for text in [
        "Product",
        "Architecture",
        "Engineering",
        "QA",
        "Security",
        "Review",
        "Release",
        "Template",
        "engineer-01 · codex",
        "dev9 · claude",
        "judge · codex",
        "peer-b · codex",
        "No observation",
        "Unfinished · activity unknown",
        "Completed",
        "#11",
        "#12",
    ] {
        assert!(list.contains(text), "{text}");
    }
    assert!(
        page.contains(r#"aria-controls="team" aria-selected="false" tabindex="-1">Team</button>"#)
    );
    assert!(!list.contains("Running") && !list.contains("Free") && !list.contains(ID));
    let activity = list
        .split_once(r#"data-role="engineer""#)
        .unwrap()
        .1
        .split_once("</details>")
        .unwrap()
        .0;
    assert!(activity.find("peer-b · codex").unwrap() < activity.find("dev9 · claude").unwrap());
    assert!(activity.contains(&format!(r#"<time data-utc="{}""#, CLOCK - 1)));
    assert!(!activity.contains("judge · codex"));
    for id in [&first, &second] {
        assert_eq!(
            list.matches(&format!(r#"aria-controls="stage-{id}-engineer""#))
                .count(),
            1
        );
        assert_eq!(
            page.matches(&format!(r#"id="stage-{id}-engineer""#))
                .count(),
            1
        );
    }
    assert!(!p.render(&["--run", &first], 0).contains("team-tab"));
    let pt = p.render(&[], 0);
    for text in [
        "Produto",
        "Arquitetura",
        "Engenharia",
        "QA",
        "Segurança",
        "Revisão",
        "Entrega",
        "Sem observação",
        "Sem conclusão · atividade desconhecida",
    ] {
        assert!(team(&pt).contains(text), "{text}");
    }
    assert!(pt.contains(">Equipa</button>"));
}

#[test]
fn medians_use_measured_stage_starts_not_skips_or_today_and_keep_detailed_means() {
    let f = Fixture::new(); // two skipped worker groups
    let now = today();
    for (n, ms) in [(7, 11000), (6, 3000), (5, 1000), (4, 5000)] {
        run(
            &f.p,
            n,
            now - n * DAY,
            &[("engineer", "demo", "codex", Some(ms))],
        );
    }
    run(
        &f.p,
        8,
        now - 8 * DAY,
        &[("engineer", "older", "codex", Some(9000))],
    );
    run(&f.p, 9, now, &[("engineer", "today", "codex", Some(20000))]);
    run(&f.p, 10, now - DAY, &[("engineer", "open", "codex", None)]);
    run(
        &f.p,
        11,
        now - DAY,
        &[("reviewer", "critic", "claude", None)],
    );
    let page = f.p.render(&["--lang", "en"], 0);
    let week = window(&page, 7);
    let month = window(&page, 30);
    assert!(
        week.contains("Engineering</th><td>4 s</td><td>4/5</td>"),
        "{week}"
    );
    assert!(week.contains("Review</th><td>—</td><td>0/1</td>"));
    assert!(month.contains("Engineering</th><td>5 s</td><td>5/6</td>"));
    assert!(page.contains("Run · Engineering</th><td>6/7</td><td>49000 ms</td><td>8167 ms</td>"));
    assert!(
        team(&page)
            .split_once("data-period=")
            .unwrap()
            .0
            .contains("today · codex")
    );
    assert!(team(&page).contains("Complete days in UTC"));
}

#[test]
fn full_team_separates_qa_review_from_generation_and_counts_a_shared_plan_once() {
    let f = Fixture::new();
    for id in [PLAN, QA, RETRY] {
        let path =
            f.p.0
                .join(".factory")
                .join(PLAN)
                .join(format!("history-{id}.tsv"));
        let text = fs::read_to_string(&path)
            .unwrap()
            .replace(&CLOCK.to_string(), &(today() - DAY).to_string());
        fs::write(path, text).unwrap();
    }
    let roles = [
        "product",
        "architect",
        "engineer",
        "qa",
        "security",
        "reviewer",
        "release",
    ];
    let rows = roles.map(|r| (r, r, "codex", Some(10)));
    let id = run(&f.p, 12, today() - DAY, &rows);
    let page = f.p.render(&["--lang", "en"], 0);
    for role in roles {
        assert!(team(&page).contains(&format!(r#"aria-controls="stage-{id}-{role}""#)));
    }
    let week = window(&page, 7);
    for text in [
        "Planning · Product</th><td>0 ms</td><td>1/1",
        "QA generation</th><td>8 ms</td><td>2/2",
        "QA review</th><td>10 ms</td><td>1/1",
    ] {
        assert!(week.contains(text), "{text}");
    }
    assert!(team(&page).contains("Stopped"));
    assert!(team(&page).contains(&format!(r#"aria-controls="stage-{QA}-qa""#)));
    for id in [ID, SECOND] {
        fs::remove_dir_all(f.p.0.join(".factory").join(id)).unwrap();
    }
    let waiting = f.p.render(&["--lang", "en"], 0);
    assert!(team(&waiting).contains("Waiting for human review"));
}

#[test]
fn unverified_identity_is_never_used_as_a_worker_name() {
    let p = Project::new();
    let id = run(
        &p,
        4,
        CLOCK,
        &[
            ("engineer", "<PRIVATE_MARKER>", "codex", Some(1)),
            ("reviewer", "other", "claude", None),
        ],
    );
    let report = p.0.join(".factory").join(id).join("report.txt");
    let text = fs::read_to_string(&report).unwrap();
    for binding in ["other codex OpenAI", "other claude OpenAI"] {
        fs::write(&report, text.replace("other claude Anthropic", binding)).unwrap();
        let page = p.render(&["--lang", "en"], 0);
        assert!(team(&page).contains("Worker unknown · codex"));
        assert!(team(&page).contains("Worker unknown · claude"));
        assert!(!team(&page).contains("other · claude"));
    }
}

#[test]
fn stage_dates_can_cross_midnight_and_half_milliseconds_are_not_rounded_away() {
    let p = Project::new();
    let first = today() - 7 * DAY;
    for (n, ms) in [(7, 0), (8, 1)] {
        let id = run(&p, n, first - 1, &[("engineer", "dev", "codex", Some(ms))]);
        let path =
            p.0.join(".factory")
                .join(&id)
                .join(format!("history-{id}.tsv"));
        let text = fs::read_to_string(&path).unwrap().replace(
            &format!("{}\tbegin\tengineer", first - 1),
            &format!("{first}\tbegin\tengineer"),
        );
        fs::write(path, text).unwrap();
    }
    run(
        &p,
        9,
        today() - 30 * DAY,
        &[("engineer", "dev", "codex", Some(6))],
    );
    run(
        &p,
        10,
        today() - 30 * DAY - 1,
        &[("engineer", "dev", "codex", Some(7))],
    );
    let page = p.render(&["--lang", "en"], 0);
    assert!(window(&page, 7).contains("Engineering</th><td>0.5 ms</td><td>2/2"));
    assert!(window(&page, 30).contains("Engineering</th><td>1 ms</td><td>3/3"));
}

#[path = "team/results.rs"]
mod results;
