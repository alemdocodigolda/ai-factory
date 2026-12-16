use super::*;

const THIRD: &str = "factory.Example126";

fn hash(p: &Project, input: &str) -> String {
    let path = p.0.join("key");
    fs::write(&path, input).unwrap();
    digest(&path)
}

fn project_id(p: &Project) -> String {
    hash(p, p.0.canonicalize().unwrap().to_str().unwrap())
}

fn local(p: &Project, run: &str, project: &str, id: &str, version: &str) -> PathBuf {
    let dir = p.0.join(".factory").join(run);
    fs::create_dir_all(&dir).unwrap();
    let task = version.repeat(64);
    let revision = version.repeat(40);
    let base = "a".repeat(64);
    let proof = hash(
        p,
        &format!(
            "local_task=local:{id}\nproject_sha256={project}\nprofile=Node\nrevision={revision}\nbase_sha256={base}\ntask_sha256={task}\n"
        ),
    );
    let report = format!(
        "profile=Node\nlocal_task=local:{id}\nproject_sha256={project}\nrevision={revision}\ntask_sha256={task}\ntask_review_sha256={proof}\nfile=src/PRIVATE_SOURCE\nengineer=worker codex OpenAI\nreviewer=judge claude Anthropic\nbase_sha256={base}\nacceptance_sha256={task}\nbase_passed=3\nbase_satisfied=false\ndispatch=engineer\ncandidate_passed=3\ncandidate_satisfied=true\ndispatch=reviewer\nreview=approved\ncandidate_sha256={task}\npatch_sha256={task}\ncontext=<i>PRIVATE_NOTE</i>\nelapsed_ms=105\nautomatic_feedback=review_required\nstate=review_required\n"
    );
    fs::write(dir.join("report.txt"), report).unwrap();
    fs::write(dir.join("stages-v1.tsv"),format!("v1\trun\t{run}\t-\nbegin\tbase\t-\t-\nend\tok\t0\nbegin\tworker\tengineer\tcodex\nend\tok\t40\nbegin\tcandidate\t-\t-\nend\tok\t30\nbegin\tworker\treviewer\tclaude\nend\tok\t30\n")).unwrap();
    dir
}

fn dated(p: &Project, run: &str, task: &str, start: u64) {
    let mut text = format!("v1\t{}\t{}\trun\t{run}\t-\n", project_id(p), hash(p, task));
    for (i, label) in [
        "start\t-",
        "begin\tbase",
        "end\tbase",
        "begin\tengineer",
        "end\tengineer",
        "begin\tcandidate",
        "end\tcandidate",
        "begin\treviewer",
        "end\treviewer",
    ]
    .iter()
    .enumerate()
    {
        text += &format!("{}\t1709164800123\t{label}\n", start + i as u64);
    }
    fs::write(
        p.0.join(".factory")
            .join(run)
            .join(format!("history-{run}.tsv")),
        text,
    )
    .unwrap();
}

#[test]
fn local_versions_share_one_task_but_keep_their_own_decisions_and_evidence() {
    let p = Project::new();
    let project = project_id(&p);
    let dirs = [
        local(&p, ID, &project, "81", "b"),
        local(&p, SECOND, &project, "81", "c"),
        local(&p, THIRD, &project, "82", "d"),
    ];
    // Before local task grouping, the clock used the individual attempt ID.
    dated(&p, ID, ID, 1);
    dated(&p, SECOND, "local:81", 11);
    dated(&p, THIRD, "local:82", 21);
    decision(&p, ID, "approve");
    let note = p.submit();
    for bin in ["git", "gh", "codex", "claude", "node", "cargo", "curl"] {
        let path = p.0.join(bin);
        fs::write(&path, "#!/bin/sh\necho unexpected >> unexpected\nexit 1\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let before = dirs.each_ref().map(|d| snapshot(d));
    let automatic = p.summary("--automatic", 0);
    assert_eq!(
        automatic.lines().next(),
        Some("automatic=complete attempts=3 tasks=2 extra_attempts=1 unresolved=0")
    );
    let rows = automatic.lines().skip(1).collect::<Vec<_>>();
    let key = |i: usize| rows[i].split_whitespace().nth(1).unwrap();
    assert_eq!(key(0), key(1));
    assert_ne!(key(1), key(2));
    assert!(
        rows[0].contains("human=approve")
            && rows[0].contains("local_task=local:81 task_version=bbbbbbbbbbbb")
    );
    assert!(
        rows[1].contains("human=missing")
            && rows[1].contains("local_task=local:81 task_version=cccccccccccc")
    );
    includes(
        &p.history(ID, &note),
        &[
            "local_task=local:81",
            "task_version=bbbbbbbbbbbb",
            &format!("revision={}", "b".repeat(40)),
            "human_decision=approve",
        ],
    );
    for lang in ["pt", "en"] {
        let html = p.board(&["--lang", lang]);
        evolution(
            &html,
            &[
                ("verified", 3),
                ("tasks", 2),
                ("extra", 1),
                ("unresolved", 0),
            ],
        );
        assert_eq!(html.matches("data-attempts=\"2\"").count(), 1);
        assert_eq!(html.matches("data-attempts=\"1\"").count(), 1);
        assert_eq!(html.matches("data-history=").count(), 3);
        assert!(html.contains("<strong>Local · 81 · cccccccccccc</strong>"));
        let card = html
            .split_once("<strong>Local · 81")
            .unwrap()
            .1
            .split_once("</article>")
            .unwrap()
            .0;
        let history = card.split_once("<ol>").unwrap().1;
        for (run, version, choice) in [
            (ID, "bbbbbbbbbbbb", "approve"),
            (SECOND, "cccccccccccc", "missing"),
        ] {
            let item = history
                .split_once(&format!("<code>{run}</code>"))
                .unwrap()
                .1
                .split_once("</li>")
                .unwrap()
                .0;
            assert!(
                item.contains(&format!("Local · 81 · {version}"))
                    && item.contains(&format!("data-human=\"{choice}\""))
            );
        }
        let older = p.board(&["--run", ID, "--lang", lang]);
        assert!(older.contains("Local · 81 · bbbbbbbbbbbb") && !older.contains("factory decide"));
        assert!(card.contains(&format!("--run {SECOND} --gate review")));
        assert!(!card.contains(&format!("--run {ID} --gate review")));
        assert!(!html.contains(&project) && !html.contains("PRIVATE_SOURCE"));
        assert_eq!(p.board(&["--lang", lang]), html);
    }
    assert_eq!(p.summary("--automatic", 0), automatic);
    assert_eq!(dirs.each_ref().map(|d| snapshot(d)), before);
    assert!(!p.0.join("unexpected").exists());
    fs::copy(dirs[0].join("decision.txt"), dirs[1].join("decision.txt")).unwrap();
    let after = p.summary("--automatic", 1);
    assert!(after.contains("attempts=2 tasks=2 extra_attempts=0 unresolved=1"));
    assert!(after.contains(&format!("unresolved run={SECOND}")));
}

#[test]
fn local_ids_do_not_collapse_other_projects_issues_manual_or_legacy_runs() {
    let p = Project::new();
    let project = project_id(&p);
    local(&p, ID, &project, "81", "b");
    local(&p, SECOND, &"f".repeat(64), "81", "b");
    dated(&p, SECOND, "local:81", 1);
    for id in ["factory.Example127", "factory.Example128"] {
        p.attempt(id, 81, Some("timeout"));
    }
    let manual = p.attempt(THIRD, 81, Some("timeout")).join("report.txt");
    let text = fs::read_to_string(&manual).unwrap();
    fs::write(
        &manual,
        text.replace("repository=PRIVATE/project\nissue=81\n", ""),
    )
    .unwrap();
    let pilot = p.0.join(".factory/factory.Example129");
    fs::create_dir_all(&pilot).unwrap();
    fs::write(pilot.join("report.txt"),format!("task=factory version\nagent=codex\nprovider=OpenAI\nbase_sha256={}\nstop_stage=base\nstop_reason=checks_failed\nelapsed_ms=10\nautomatic_feedback=checks_failed\nstate=failed\n","a".repeat(64))).unwrap();
    let html = p.board(&["--lang", "en"]);
    evolution(&html, &[("verified", 6), ("tasks", 5), ("extra", 1)]);
    assert_eq!(html.matches("<strong>Local · 81").count(), 2);
    assert_eq!(html.matches("<strong>Task #81").count(), 1);
    assert!(!html.contains("data-history="));
    let summary = p.summary("--automatic", 0);
    assert!(summary.contains("attempts=6 tasks=5 extra_attempts=1 unresolved=0"));
    let keys = summary
        .lines()
        .skip(1)
        .map(|row| row.split_whitespace().nth(1).unwrap())
        .collect::<Vec<_>>();
    assert_ne!(keys[0], keys[1]);
    assert_eq!(keys[3], keys[4]);
}

#[test]
fn invalid_local_identities_stay_separate_and_unverified() {
    let p = Project::new();
    let project = project_id(&p);
    local(&p, ID, &project, "81", "b");
    let path = local(&p, SECOND, &project, "81", "b").join("report.txt");
    dated(&p, SECOND, SECOND, 1);
    let report = fs::read_to_string(&path).unwrap();
    for bad in [
        report.replace("local:81", "local:<em>PRIVATE_NOTE</em>"),
        report.replace("local:81", "local:../81"),
        report.replace("local:81", "local:81\nlocal_task=local:81"),
        report.replace("project_sha256=", "project_sha256=0"),
        report.replace("task_review_sha256=", "unused="),
        report.replace("task_sha256=", "task_sha256=bad-"),
        report.replace("revision=", "revision=0"),
        format!("repository=PRIVATE/project\nissue=81\n{report}"),
        format!("task=factory version\n{report}"),
    ] {
        fs::write(&path, bad).unwrap();
        let summary = p.summary("--automatic", 1);
        assert!(summary.contains("attempts=1 tasks=1 extra_attempts=0 unresolved=1"));
        assert!(summary.ends_with(&format!("unresolved run={SECOND}\n")));
        let html = p.board(&[]);
        evolution(&html, &[("verified", 1), ("tasks", 1), ("unresolved", 1)]);
        assert_eq!(html.matches("data-attempts=\"1\"").count(), 2);
        assert!(!html.contains("data-history="));
        assert!(!p.board(&["--run", SECOND]).contains("Local ·"));
    }
}

#[test]
fn dated_local_runs_use_the_task_id_and_never_a_different_plan_or_task() {
    let p = Project::new();
    let dir = local(&p, ID, &project_id(&p), "81", "c");
    dated(&p, ID, "local:82", 1);
    assert!(!p.board(&[]).contains("data-history="));
    let report = dir.join("report.txt");
    let original = fs::read_to_string(&report).unwrap();
    let digest = "d".repeat(64);
    fs::write(
        &report,
        format!("plan_id={PLAN}\nplan_sha256={digest}\nreview_sha256={digest}\n{original}"),
    )
    .unwrap();
    for key in [ID, "local:81"] {
        dated(&p, ID, key, 1);
        for path in [
            dir.join("stages-v1.tsv"),
            dir.join(format!("history-{ID}.tsv")),
        ] {
            let text = fs::read_to_string(&path).unwrap();
            fs::write(
                path,
                text.replacen(&format!("run\t{ID}\t-"), &format!("run\t{ID}\t{PLAN}"), 1),
            )
            .unwrap();
        }
        let html = p.board(&[]);
        assert_eq!(html.contains("data-history="), key == "local:81");
        assert_eq!(
            html.contains("data-selected-qa=\"unknown\""),
            key == "local:81"
        );
        assert!(
            p.summary("--automatic", 0)
                .contains("local_task=local:81 task_version=cccccccccccc")
        );
    }
}

#[test]
fn recurring_local_failures_count_distinct_tasks_before_suggesting_changes() {
    let p = Project::new();
    let project = project_id(&p);
    for (run, id, version) in [(ID, "81", "b"), (SECOND, "81", "c"), (THIRD, "82", "b")] {
        let dir = local(&p, run, &project, id, version);
        let text = fs::read_to_string(dir.join("report.txt")).unwrap();
        let identity = text.split_once("\nfile=").unwrap().0;
        p.attempt(run, 81, Some("timeout"));
        let path = dir.join("report.txt");
        let text = fs::read_to_string(&path).unwrap();
        fs::write(
            path,
            text.replace(
                "profile=Node\nrepository=PRIVATE/project\nissue=81",
                identity,
            ),
        )
        .unwrap();
        if run == SECOND {
            assert!(p.summary("--recurring", 0).contains("attempts=2 tasks=1"));
            assert_eq!(p.improve(), "improve=none candidates=0\n");
        }
    }
    assert!(p.improve().contains("attempts=3 tasks=2"));
    assert!(p.summary("--recurring", 0).contains("attempts=3 tasks=2"));
    evolution(
        &p.board(&[]),
        &[("tasks", 2), ("extra", 1), ("proposals", 1)],
    );
}
