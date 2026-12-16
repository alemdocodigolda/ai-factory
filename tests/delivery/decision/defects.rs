use super::*;

const DAY: u64 = 86_400_000;

fn today() -> u64 {
    UNIX_EPOCH.elapsed().unwrap().as_secs() / 86400 * DAY
}

fn start() -> (Fixture, String, String) {
    let p = Fixture::new();
    p.approve();
    p.github_origin();
    let base = p.git(&["rev-parse", "HEAD"]);
    let one = p.change(2);
    (p, base, one)
}

fn merged(p: &Fixture, id: &str, sha: &str, ms: u64) -> String {
    let stamp = p.0.join(".factory").join(id).join("decision-time.tsv");
    fs::rename(&stamp, stamp.with_extension("legacy")).unwrap();
    let row = p.integration_row(id, "-", sha);
    let (main, _) = row.rsplit_once('\t').unwrap();
    format!("{main}\t{ms}\n")
}

fn defect_file(p: &Fixture, rows: &str) -> std::path::PathBuf {
    let root = p.0.metadata().unwrap();
    let path = p.0.join(".factory/defects.tsv");
    fs::write(&path, format!("v1\t{}:{}\n{rows}", root.dev(), root.ino())).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    path
}

fn panel(page: &str, days: usize) -> &str {
    page.split_once(&format!("<section data-period=\"{days}\""))
        .unwrap()
        .1
        .split_once("</section>")
        .unwrap()
        .0
        .split_once("<div class=\"defects\">")
        .expect("confirmed defects")
        .1
}

#[test]
fn defects_count_individual_first_confirmations_across_two_changes_of_one_task() {
    let (p, base, one) = start();
    let two = second_integration(&p, &base);
    let now = today();
    let a = now - 32 * DAY;
    let b = now - 21 * DAY;
    let left = merged(&p, RUN, &one, a);
    let right = merged(&p, AGAIN, &two, b);
    p.integrations(&format!("{left}{right}"));
    let first = |key: u8, days| {
        format!(
            "confirmed\t{RUN}\t{one}\t{a}\t{key:064x}\t{}\n",
            now - days * DAY
        )
    };
    let second = format!(
        "confirmed\t{AGAIN}\t{two}\t{b}\t{:064x}\t{}\n",
        4,
        now - 6 * DAY
    );
    let rows = format!(
        "{}{}{}{}{}{}{}{}checked\t{RUN}\t{one}\t{a}\t-\t{now}\n",
        first(1, 2),
        first(1, 2),
        first(2, 3),
        first(2, 4),
        first(3, 4),
        first(3, 11),
        second,
        first(5, 1)
    );
    defect_file(&p, &rows);
    let page = p.view_integrations("en");
    let week = panel(&page, 7);
    assert!(week.contains("Confirmed defects"));
    assert!(week.contains("3 defects · 2 changes · 1 task"));
    assert!(week.contains("1 defect · 1 change · 1 task"));
    assert!(week.contains("Follow-up · 1/2"));
    assert!(week.contains("Open windows · 1"));
    assert!(week.contains("Missing follow-up · 1"));
    assert!(panel(&page, 30).contains("4 defects · 2 changes · 1 task"));
    for id in [RUN, AGAIN] {
        assert!(week.contains(&format!("aria-controls=\"observation-{id}\"")));
        assert_eq!(page.matches(&format!("id=\"observation-{id}\"")).count(), 1);
    }
    assert_eq!(page.matches("data-defect-date").count(), 4);
    for id in 1..=5 {
        assert!(!page.contains(&format!("{id:064x}")))
    }
    assert_eq!(page, p.view_integrations("en"));
    let selected = p.panel("pt");
    assert!(selected.contains(&format!(
        r#"Fim da observação · <time data-utc="{}""#,
        a + 30 * DAY
    )));
    assert!(selected.contains(&format!(r#"Seguimento até · <time data-utc="{now}""#)));
    assert_eq!(selected.matches("data-defect-date").count(), 3);
    assert!(!selected.contains(AGAIN));
    assert!(!selected.contains("class=\"defects\""));
    p.integrations(&format!("{left}{}", right.replace("merged", "superseded")));
    let corrected = p.view_integrations("pt");
    assert!(panel(&corrected, 7).contains("2 defeitos · 1 alteração · 1 tarefa"));
}

#[test]
fn defects_require_explicit_tracking_before_zero_and_accept_the_exact_cutoff() {
    let (p, _, sha) = start();
    let now = today();
    let start = now - 32 * DAY;
    p.integrations(&merged(&p, RUN, &sha, start));
    let event = |ms| format!("confirmed\t{RUN}\t{sha}\t{start}\t{:064x}\t{ms}\n", 1);
    let last = start + 30 * DAY;
    let rows = format!(
        "{}{}{}",
        event(start - 1),
        event(last + 1),
        event(now + DAY)
    );
    for contents in ["", &rows] {
        defect_file(&p, contents);
        let page = p.view_integrations("en");
        assert!(panel(&page, 7).contains("Follow-up unavailable"));
        assert!(!panel(&page, 7).contains("0 defects"));
    }
    let checked = format!("checked\t{RUN}\t{sha}\t{start}\t-\t{last}\n");
    defect_file(&p, &format!("{rows}{checked}"));
    let page = p.view_integrations("en");
    assert!(panel(&page, 7).contains("0 defects · 0 changes · 0 tasks"));
    assert!(panel(&page, 7).contains("Open windows · 0"));
    let yes = event(last);
    defect_file(&p, &format!("{rows}{checked}{yes}"));
    let page = p.view_integrations("en");
    assert!(panel(&page, 7).contains("1 defect · 1 change · 1 task"));
    assert_eq!(page.matches("data-defect-date").count(), 1);
    defect_file(
        &p,
        &format!("{checked}{yes}{}", yes.replace("confirmed", "superseded")),
    );
    assert!(panel(&p.view_integrations("en"), 7).contains("0 defects"));
    defect_file(
        &p,
        &format!("{checked}{}", checked.replace("checked", "superseded")),
    );
    assert!(panel(&p.view_integrations("en"), 7).contains("Follow-up unavailable"));
}

#[test]
fn defects_reject_foreign_unbound_suspected_and_private_incident_text() {
    let (p, _, sha) = start();
    let now = today();
    let start = now - 4 * DAY;
    p.integrations(&merged(&p, RUN, &sha, start));
    let key = "d".repeat(64);
    let row = format!("confirmed\t{RUN}\t{sha}\t{start}\t{key}\t{}\n", now - DAY);
    let rows = [
        row.replace(RUN, AGAIN),
        row.replace(&sha, &"e".repeat(40)),
        row.replace(&start.to_string(), &(start + DAY).to_string()),
        row.replace("confirmed", "suspected"),
        row.replace("confirmed", "trial"),
        row.replace(&key, "PRIVATE_MARKER"),
        row.replace('\n', "\tPRIVATE_MARKER\n"),
    ]
    .concat();
    let path = defect_file(&p, &rows);
    let verify = || {
        let page = p.view_integrations("en");
        assert!(!page.contains("data-defect-date"));
        assert!(!page.contains(&key));
        assert!(panel(&page, 7).contains("Follow-up unavailable"));
    };
    verify();
    defect_file(&p, &format!("{rows}{row}"));
    assert_eq!(
        p.view_integrations("en")
            .matches("data-defect-date")
            .count(),
        1
    );
    fs::write(&path, format!("v1\t0:0\n{row}")).unwrap();
    verify();
    defect_file(&p, &row);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    verify();
    p.integrations("");
    defect_file(&p, &row);
    verify();
}

#[test]
fn defects_never_count_an_unmerged_draft() {
    let p = Fixture::new();
    p.approve();
    assert!(p.deliver("FAIL_PR", "no").status.success());
    p.github_origin();
    let stamp = today() - DAY;
    defect_file(
        &p,
        &format!(
            "confirmed\t{RUN}\t{}\t{stamp}\t{}\t{stamp}\n",
            "a".repeat(40),
            "b".repeat(64)
        ),
    );
    let page = p.view_integrations("en");
    assert!(page.contains(LINK));
    assert!(panel(&page, 7).contains("Follow-up unavailable"));
    assert!(!panel(&page, 7).contains("Follow-up · 0/0"));
    assert!(!page.contains("data-defect-date"));
}

#[test]
fn defects_resolve_conflicting_assignments_before_the_run_filter_and_keep_other_evidence() {
    let (p, base, one) = start();
    let two = second_integration(&p, &base);
    let now = today();
    let a = now - 4 * DAY;
    let b = now - 2 * DAY;
    let left = merged(&p, RUN, &one, a);
    let right = merged(&p, AGAIN, &two, b);
    p.integrations(&format!("{left}{right}"));
    let key = "f".repeat(64);
    let x = format!("confirmed\t{RUN}\t{one}\t{a}\t{key}\t{a}\n");
    let y = format!(
        "confirmed\t{AGAIN}\t{two}\t{b}\t{}\t{b}\n",
        key.to_uppercase()
    );
    let z = format!("confirmed\t{RUN}\t{one}\t{a}\t{}\t{a}\n", "e".repeat(64));
    let checked =
        format!("checked\t{RUN}\t{one}\t{a}\t-\t{now}\nchecked\t{AGAIN}\t{two}\t{b}\t-\t{now}\n");
    let rows = format!("{x}{y}{z}{checked}");
    defect_file(&p, &rows);
    let page = p.view_integrations("en");
    let week = panel(&page, 7);
    assert!(week.contains("1 defect · 1 change · 1 task"));
    assert!(week.contains("Follow-up · 0/2"));
    assert_eq!(p.panel("en").matches("data-defect-date").count(), 1);
    defect_file(
        &p,
        &format!("{}{rows}", y.replace("confirmed", "superseded")),
    );
    let corrected = p.view_integrations("en");
    assert!(panel(&corrected, 7).contains("2 defects · 1 change · 1 task"));
    assert!(panel(&corrected, 7).contains("Follow-up · 2/2"));
    assert_eq!(p.panel("pt").matches("data-defect-date").count(), 2);
}
