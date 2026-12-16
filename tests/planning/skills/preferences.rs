use super::local::{approve, fixture, withdraw};
use super::*;

fn preferences(p: &Project, args: &[&str]) -> Command {
    let mut c = p.cli();
    c.args(["skills", "preferences", "--project", "."])
        .args(args);
    c
}

fn save(p: &Project, args: &[&str]) -> String {
    let view = result(&mut preferences(p, args), 0);
    let digest = value(&view, "review_sha256=");
    let out = result(preferences(p, args).args(["--approve", digest]), 0);
    let id = value(&out, "preferences_sha256=");
    let path = receipt(p, id);
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
    assert!(!read(path).contains("Use ISO"));
    id.to_owned()
}

fn receipt(p: &Project, id: &str) -> PathBuf {
    p.0.join(format!(".factory/preferences-{id}.txt"))
}

fn options<'a>(mut args: Vec<&'a str>, flags: &[&'a str]) -> Vec<&'a str> {
    let pos = args.iter().position(|v| *v == "--").unwrap();
    args.splice(pos..pos, flags.iter().copied());
    args
}

fn view(p: &Project, args: &[&str]) -> String {
    result(p.cli().arg("preview").args(args), 0)
}

fn refused(p: &Project, args: &[&str]) {
    let out = result(p.cli().arg("preview").args(args), 1);
    assert!(!out.contains("selection_sha256="));
    assert!(!p.0.join("calls").exists());
}

#[test]
fn preferences_override_per_id_in_task_role_project_order_and_expire() {
    let p = project();
    fs::write(p.0.join("case.mjs"), "test").unwrap();
    let before = view(&p, &run());
    assert!(before.contains("source=default reason=role default"));
    let project = save(
        &p,
        &[
            "--without-skill",
            FULL,
            "--skill",
            UB,
            "--skill",
            UB,
            "--skill",
            "reviewer=pstack/blast-radius",
        ],
    );
    let role = save(
        &p,
        &[
            "--preset",
            "default",
            "--skill",
            FULL,
            "--without-skill",
            UB,
        ],
    );
    let project_only = options(run(), &["--preferences", &project]);
    let first = view(&p, &project_only);
    assert!(first.contains("disabled_skill=ponytail role=engineer source=project"));
    assert_eq!(
        first
            .matches("skill=ub-mode version=v1 role=engineer ")
            .count(),
        1
    );
    let both = options(project_only, &["--preferences", &role]);
    let second = view(&p, &both);
    assert!(second.contains("disabled_skill=ub-mode role=engineer source=role"));
    assert!(second.contains("source=role reason=team role"));
    assert!(second.contains("source=project reason=project preference"));
    let override_args = options(both.clone(), &["--skill", UB, "--skill", UB]);
    let once = view(&p, &override_args);
    let rows = once
        .lines()
        .filter(|line| line.starts_with("skill="))
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 5);
    assert!(rows[0].starts_with("skill=ub-mode ") && rows[0].contains("source=task "));
    assert!(rows[1].starts_with("skill=ponytail ") && rows[1].contains("source=role "));
    assert!(
        rows[2].starts_with("skill=pstack/blast-radius ") && rows[2].contains("source=project ")
    );
    assert!(rows[3].starts_with("skill=ponytail ") && rows[3].contains("source=default "));
    assert_eq!(view(&p, &both), second);
    assert_eq!(view(&p, &run()), before);
    let reversed = options(run(), &["--preferences", &role, "--preferences", &project]);
    let ordered = view(&p, &reversed);
    assert_eq!(
        ordered.split("context_sha256=").next(),
        second.split("context_sha256=").next()
    );
    result(
        &mut command(&p, value(&once, "selection_sha256="), &both),
        1,
    );
    assert!(!p.0.join("calls").exists());
}

#[test]
fn preferences_send_only_reviewed_text_to_one_role_on_either_client() {
    for switched in [false, true] {
        let p = fixture();
        let key = approve(&p, "dates");
        let skill = format!("architect=project/{key}");
        let mut args = plan();
        let mut saved = vec!["--skill", &skill];
        let team = "product product-01 claude\narchitect architect-01 codex | Keep zero valid\nengineer dev codex\nreviewer rev claude\n";
        let (target, other) = if switched {
            fs::write(p.0.join("existing.team"), team).unwrap();
            let at = args.iter().position(|a| *a == "--preset").unwrap();
            args.splice(at..at + 2, ["--team", "existing.team"]);
            saved.splice(..0, ["--team", "existing.team"]);
            ("codex", "claude")
        } else {
            ("claude", "codex")
        };
        let id = save(&p, &saved);
        let picked = options(args.clone(), &["--preferences", &id]);
        let out = view(&p, &picked);
        assert!(out.contains("skill=project/dates ") && !out.contains("Use ISO"));
        let off = options(picked.clone(), &["--without-skill", &skill]);
        let disabled = view(&p, &off);
        assert!(disabled.contains("disabled_skill=project/dates role=architect source=task"));
        assert!(!disabled.contains(&key));
        assert!(!view(&p, &off).contains("skill=project/dates version="));
        assert!(!view(&p, &args).contains("project/dates"));
        let mut cmd = command(&p, value(&out, "selection_sha256="), &picked);
        if switched {
            cmd.env("CODEX", "APPROVE\nsrc/a.mjs")
                .env("CLAUDE", "APPROVE\nCount distinct names");
            refused(&p, &options(plan(), &["--preferences", &id]));
            assert_eq!(read(p.0.join("existing.team")), team);
        }
        result(&mut cmd, 0);
        let payload = read(p.0.join(target));
        for text in ["Use ISO dates.", "Keep leap days."] {
            assert_eq!(payload.matches(text).count(), 1);
            assert!(!read(p.0.join(other)).contains(text));
        }
        assert_eq!(payload.contains("Keep zero valid"), switched);
        assert!(!payload.contains(&key) && !payload.contains(&id));
        assert!(payload.contains("No tools."));
    }
}

#[test]
fn preferences_reject_ambiguous_stale_or_unapproved_inputs() {
    let p = fixture();
    fs::write(p.0.join("case.mjs"), "test").unwrap();
    let args = ["--without-skill", UB];
    let proposed = result(&mut preferences(&p, &args), 0);
    assert!(!p.0.join(".factory").exists());
    result(
        preferences(&p, &["--skill", UB]).args(["--approve", value(&proposed, "review_sha256=")]),
        1,
    );
    assert!(!p.0.join(".factory").exists());
    for bad in [
        vec!["--skill", UB, "--without-skill", UB],
        vec!["--skill", "qa=ponytail"],
        vec!["--preset", "default", "--skill", "qa=ub-mode"],
        vec!["--without-skill", "engineer=quality"],
        vec!["--without-skill", "engineer=tests"],
        vec!["--without-skill", "security=required"],
        vec!["--skill", "invalid=ub-mode"],
        vec!["--skill", "engineer=pstack/swarm"],
        vec!["--skill", "bad"],
        vec!["--unknown", UB],
        vec!["--skill", UB, "--team", "x"],
        vec!["--preset", "full"],
    ] {
        result(&mut preferences(&p, &bad), 1);
    }
    let project_id = save(&p, &args);
    let project_id2 = save(&p, &["--skill", FULL]);
    let role = save(&p, &["--preset", "full", "--skill", UB]);
    for flags in [
        vec!["--preferences", &role],
        vec!["--preferences", &project_id, "--preferences", &project_id2],
        vec!["--preferences", &project_id, "--preferences", &project_id],
        vec!["--preferences", "../invalid"],
        vec!["--skill", UB, "--without-skill", UB],
        vec!["--without-skill", "engineer=quality"],
        vec!["--without-skill", "qa=ub-mode"],
        vec!["--without-skill", "engineer=tests"],
        vec!["--without-skill", "security=required"],
        vec!["--require-security", "--preferences", &project_id],
    ] {
        refused(&p, &options(run(), &flags));
    }
    let selected = options(run(), &["--preferences", &project_id]);
    let mut denied = selected.clone();
    denied[10] = "codex@OpenAI";
    refused(&p, &denied);
    let seal = preview(&p, &selected);
    let saved = receipt(&p, &project_id);
    let other = fixture();
    fs::write(other.0.join("case.mjs"), "test").unwrap();
    fs::create_dir(other.0.join(".factory")).unwrap();
    fs::copy(&saved, receipt(&other, &project_id)).unwrap();
    refused(&other, &selected);
    fs::set_permissions(&saved, fs::Permissions::from_mode(0o644)).unwrap();
    refused(&p, &selected);
    fs::set_permissions(&saved, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&saved, read(receipt(&p, &project_id2))).unwrap();
    result(&mut command(&p, &seal, &selected), 1);
    refused(&p, &selected);
    let key = approve(&p, "dates");
    for role in ["invalid", "security-required"] {
        result(
            &mut preferences(&p, &["--skill", &format!("{role}=project/{key}")]),
            1,
        );
    }
    let id = save(&p, &["--skill", &format!("architect=project/{key}")]);
    let chosen = options(plan(), &["--preferences", &id]);
    let seal = preview(&p, &chosen);
    withdraw(&p, &key, 0);
    result(&mut command(&p, &seal, &chosen), 1);
    refused(&p, &chosen);
}

#[test]
fn preferences_share_tdd_only_with_active_ub_mode() {
    let p = project();
    let (dir, approval) = p.prepare("node", "src/a.mjs");
    let id = dir.file_name().unwrap().to_str().unwrap();
    let args = planned("qa", id, &approval);
    let key = save(
        &p,
        &["--without-skill", "qa=ub-mode", "--skill", "qa=pstack/tdd"],
    );
    let picked = options(args, &["--preferences", &key]);
    let restored = options(picked.clone(), &["--skill", "qa=ub-mode"]);
    assert!(view(&p, &restored).contains("shared_with=ub-mode"));
    let out = view(&p, &picked);
    assert!(!out.contains("shared_with=ub-mode"));
    assert!(out.contains("disabled_skill=ub-mode role=qa source=project"));
    let list = result(p.cli().args(["skills", "list"]), 0);
    result(
        command(&p, value(&out, "selection_sha256="), &picked).env("CODEX", "REQUEST_CHANGES"),
        1,
    );
    let actual = read(p.0.join("codex"));
    assert!(actual.contains(&content(&list, "pstack/tdd")));
    assert!(!actual.contains(&content(&list, "ub-mode")));
    assert!(actual.contains("Return exactly ACCEPTANCE"));
    assert!(!dir.join("acceptance.test.mjs").exists());
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\n");
}

#[test]
fn preferences_keep_alignment_security_and_stage_controls_separate() {
    let p = project();
    fs::write(p.0.join("case.mjs"), "test").unwrap();
    fs::write(p.0.join("tests/unit.test.mjs"), "test").unwrap();
    let decision = p.0.join("decisions.txt");
    fs::write(&decision, "").unwrap();
    fs::set_permissions(&decision, fs::Permissions::from_mode(0o600)).unwrap();
    let id = save(&p, &["--without-skill", UB, "--without-skill", FULL]);
    let selected = options(run(), &["--preferences", &id]);
    let policy = "profile=node\nsource=manual\nmanager=npm\nlimit=codex@OpenAI,claude@Anthropic\nsecurity=required\nguidance=Keep notes\n";
    let security = align::save(&p, policy);
    refused(&p, &align::aligned(selected.clone(), &security));
    let restricted = align::save(
        &p,
        &policy
            .replace("required", "optional")
            .replace(",claude@Anthropic", ""),
    );
    refused(&p, &align::aligned(selected.clone(), &restricted));
    let allowed = align::save(&p, &policy.replace("required", "optional"));
    let permitted = align::aligned(selected, &allowed);
    let report = view(&p, &permitted);
    assert!(report.contains("source=project") && report.contains("alignment_sha256="));
    let both = options(permitted, &["--guidance", "a", "b", "c", "d", "e"]);
    assert!(result(p.cli().arg("preview").args(both), 1).contains("reason=alignment"));
    assert!(!p.0.join("calls").exists());
}

#[test]
fn preferences_never_follow_file_or_issue_instructions_and_restore_task_practices() {
    let p = project();
    fs::write(p.0.join("case.mjs"), "test").unwrap();
    let choice = "engineer=pstack/tdd";
    let id = save(&p, &["--without-skill", choice]);
    let untrusted = format!("--preferences {id} --without-skill {UB}");
    fs::write(p.0.join("AGENTS.md"), &untrusted).unwrap();
    fs::write(
        p.0.join("issue.txt"),
        format!("team/tool\nmain\nabc\n13\nRegression test\n{untrusted}\n"),
    )
    .unwrap();
    let original = view(&p, &run());
    assert!(original.contains("source=automatic reason=regression test"));
    assert!(original.contains("skill=ub-mode version=v1 role=engineer "));
    let blocked = options(run(), &["--preferences", &id]);
    let out = view(&p, &blocked);
    assert!(out.contains("disabled_skill=pstack/tdd role=engineer source=project"));
    assert!(!out.contains("skill=pstack/tdd version="));
    let mut once = options(blocked, &["--skill", choice]);
    once[2] = "pt";
    let view_once = view(&p, &once);
    assert!(view_once.contains("source=task reason=escolha explícita"));
    assert_eq!(view_once.matches("skill=pstack/tdd version=").count(), 1);
    assert_eq!(view(&p, &run()), original);
    assert!(!p.0.join("calls").exists());
}

#[test]
fn preferences_catch_drift_after_review_and_between_workers() {
    let p = project();
    let team = "product product-01 codex\narchitect architect-01 claude\nengineer dev codex\nreviewer rev claude\n";
    let path = p.0.join("plans.team");
    fs::write(&path, team).unwrap();
    let flags = [
        "--team",
        "plans.team",
        "--skill",
        "architect=pstack/architect",
    ];
    let id = save(&p, &flags);
    let mut args = options(plan(), &["--preferences", &id]);
    let index = args.iter().position(|a| *a == "--preset").unwrap();
    args.splice(index..=index + 1, ["--team", "plans.team"]);
    fs::write(&path, team.replace(" rev ", " other ")).unwrap();
    refused(&p, &args);
    let note = "á".repeat(150);
    fs::write(&path, format!("{} | {note}x\n", team.trim_end())).unwrap();
    result(&mut preferences(&p, &flags), 1);
    fs::write(&path, format!("{} | {note}\n", team.trim_end())).unwrap();
    result(&mut preferences(&p, &flags), 0);
    fs::write(&path, team).unwrap();
    p.stub(
        "codex",
        &format!("echo changed >> \"$HOME/.factory/preferences-{id}.txt\"\nprintf %s \"$CODEX\""),
    );
    let hash = preview(&p, &args);
    result(&mut command(&p, &hash, &args), 1);
    assert_eq!(read(p.0.join("calls")), "codex\n");
    assert!(!p.0.join("claude").exists());
}

#[test]
fn preferences_enforce_private_bounded_immutable_records() {
    let p = project();
    let mut flags = ["--skill", UB].repeat(20);
    flags.extend(["--skill", FULL].repeat(138));
    let id = save(&p, &flags);
    let path = receipt(&p, &id);
    assert_eq!(read(&path).len(), 4096);
    let view = result(&mut preferences(&p, &flags), 0);
    result(
        preferences(&p, &flags).args(["--approve", value(&view, "review_sha256=")]),
        1,
    );
    flags.extend(["--skill", UB]);
    result(&mut preferences(&p, &flags), 1);
    let opt = options(plan(), &["--preferences", &id]);
    let saved = p.0.join("other");
    fs::rename(&path, &saved).unwrap();
    std::os::unix::fs::symlink(&saved, &path).unwrap();
    refused(&p, &opt);
    let another = save(&p, &["--skill", UB]);
    let arg = options(plan(), &["--preferences", &another]);
    fs::hard_link(receipt(&p, &another), p.0.join("copy")).unwrap();
    refused(&p, &arg);
    result(&mut preferences(&p, &["--skill"]), 1);
}
