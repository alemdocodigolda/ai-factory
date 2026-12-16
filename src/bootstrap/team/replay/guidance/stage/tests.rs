use super::*;
use std::os::unix::fs::PermissionsExt;

const TEAM: &str = "engineer dev codex\nqa qa-01 claude | Check.\nreviewer review claude";
fn worker() -> Assignment {
    Assignment {
        role: "qa",
        model: Some("claude-sonnet-4-6"),
        identity: "a".repeat(64),
    }
}

fn qa() -> Member {
    scope::team(TEAM).unwrap().remove(1)
}

#[test]
fn one_simulated_recipient_gets_only_the_reviewed_note() {
    let dir = Temp::new().unwrap();
    let review = approval::fixture(&dir.path, "Check edges.");
    let id = review.decide_now("approve");
    let mut members = scope::team(TEAM).unwrap();
    let qa = &mut members[1];
    let _hold = review.bind(&dir.path, &id.into(), &worker(), qa).unwrap();
    let client = dir.path.join("double");
    fs::write(
        &client,
        "#!/bin/sh\nset -eu\necho called >> \"$0.count\"\n/bin/cat > \"$0.prompt\"\necho OK\n",
    )
    .unwrap();
    fs::set_permissions(&client, fs::Permissions::from_mode(0o700)).unwrap();
    let prompt = qa.prompt("Goal", "format", "selected");
    assert_eq!(
        qa.adapter
            .team_reply(client.clone(), &prompt, None, false, &mut false)
            .unwrap()
            .answer
            .unwrap(),
        "OK"
    );
    assert_eq!(
        fs::read_to_string(client.with_extension("count")).unwrap(),
        "called\n"
    );
    let sent = fs::read_to_string(client.with_extension("prompt")).unwrap();
    assert_eq!(
        sent,
        self::qa()
            .prompt("Goal", "format", "selected")
            .replace("Check.", "Check edges.")
    );
    for other in [&members[0], &members[2]] {
        assert!(
            !other
                .prompt("Goal", "format", "selected")
                .contains("Check edges.")
        );
    }
}

#[test]
fn no_reuse_after_withdrawal_or_change_of_project_version_identity_model_or_scope() {
    let dir = Temp::new().unwrap();
    let review = approval::fixture(&dir.path, "Check edges.");
    assert!(
        review
            .bind(&dir.path, &"missing".into(), &worker(), &mut qa())
            .is_err()
    );
    assert!(!dir.path.join(".factory/guidance-qa-deadline.tsv").exists());
    let token = review.decide_now("approve");
    let id = OsString::from(&token);
    let bind = |m: &mut Member, w: &Assignment| review.bind(&dir.path, &id, w, m);
    let mut other = qa();
    other.name = "another".into();
    assert!(bind(&mut other, &worker()).is_err());
    let mut changed = qa();
    changed.guidance.clear();
    assert!(bind(&mut changed, &worker()).is_err());
    assert!(changed.guidance.is_empty());
    assert!(bind(&mut scope::team(TEAM).unwrap().remove(0), &worker()).is_err());
    for wrong in [
        Assignment {
            model: None,
            ..worker()
        },
        Assignment {
            model: Some("claude-opus-4-6"),
            ..worker()
        },
        Assignment {
            identity: "b".repeat(64),
            ..worker()
        },
        Assignment {
            role: "engineer",
            ..worker()
        },
    ] {
        assert!(bind(&mut qa(), &wrong).is_err());
    }
    assert!(
        review
            .bind(&dir.path.join(".factory"), &id, &worker(), &mut qa())
            .is_err()
    );
    let altered = approval::fixture(&dir.path, "Another.");
    assert!(altered.bind(&dir.path, &id, &worker(), &mut qa()).is_err());
    let task = "qa-deadline".into();
    let mut files = Files::from([(PathBuf::from("src/doctor/tools.rs"), String::new())]);
    review.check_task(&task, Profile::Rust, &files).unwrap();
    assert!(review.check_task(&task, Profile::Node, &files).is_err());
    assert!(
        review
            .check_task(&"qa-order".into(), Profile::Rust, &files)
            .is_err()
    );
    assert!(
        review
            .check_task(&task, Profile::Rust, &Files::new())
            .is_err()
    );
    files.insert("src/extra.rs".into(), String::new());
    assert!(review.check_task(&task, Profile::Rust, &files).is_err());
    assert!(bind(&mut qa(), &worker()).is_ok());
    altered.decide_now("approve");
    assert!(bind(&mut qa(), &worker()).is_err());
    review.decide_now("decline");
    assert!(bind(&mut qa(), &worker()).is_err());
    let fresh = review.decide_now("approve");
    assert!(bind(&mut qa(), &worker()).is_err());
    approval::withdraw(&dir.path, &fresh).unwrap();
    assert!(
        review
            .bind(&dir.path, &fresh.into(), &worker(), &mut qa())
            .is_err()
    );
}

#[test]
fn use_is_linked_to_the_final_selection_even_if_the_stage_later_failed() {
    let dir = Temp::new().unwrap();
    let root = &dir.path;
    let r = approval::fixture(root, "Check edges.");
    let id = r.decide_now("approve");
    let lease = || {
        r.bind(root, &OsString::from(&id), &worker(), &mut qa())
            .unwrap()
    };
    let selection = "b".repeat(64);
    let note = project::sha256(b"Check edges.").unwrap();
    let route = format!("qa\tqa-01\tclaude\tAnthropic\t{}", r.model);
    let text = format!(
        "simulation=true\nstage=qa\nselection_sha256={selection}\nassignment={route}\t{}\t{note}\ndispatch={route}\nclient_status=returned\nreported_model={}\nmodel_verification=verified\nstate=failed\n",
        r.worker, r.model
    );
    let record = |s: &str| {
        let path = root.join("simulated.tsv");
        fs::write(&path, s).unwrap();
        lease().record(root, &selection, &mut File::open(path).unwrap())
    };
    for key in [
        "stage=qa",
        "dispatch=qa",
        "reported_model=",
        "assignment=qa",
        "client_status=returned",
        "selection_sha256=",
    ] {
        assert!(record(&text.replace(key, "bad")).is_err());
    }
    for altered in [
        text.replace("state=failed", "state=pending"),
        text.replace("dispatch=qa", "dispatch=other"),
        text.replace("reported_model=claude", "reported_model=other"),
        text.replace(&note, &"d".repeat(64)),
        text.replace("assignment=qa", "assignment=reviewer"),
    ] {
        assert!(record(&altered).is_err());
    }
    record(&text.replace("=verified", "=unverified")).unwrap();
    assert!(usage(root, &selection, &text).unwrap().is_none());
    assert!(!root.join(".factory/guidance-qa-order.tsv").exists());
    {
        let mut held = lease();
        for bad in [
            format!("{id}\tbad\t{note}"),
            format!("{note}\t{selection}\t{note}"),
            format!("{id}\t{selection}\tbad"),
        ] {
            assert!(held.history.append("use", &bad).is_err());
        }
    }
    record(&text).unwrap();
    assert!(record(&text).is_err());
    approval::withdraw(root, &id).unwrap();
    let used = usage(root, &selection, &text).unwrap().unwrap();
    assert_eq!(used.approval_sha256, id);
    assert_eq!(used.current_sha256, project::sha256(b"Check.").unwrap());
    assert_eq!(used.guidance_sha256, note);
    assert_eq!(
        used.revision_sha256,
        project::sha256(r.plan.text.as_bytes()).unwrap()
    );
    assert_eq!(used.target, "qa-deadline");
    assert!(
        used.verify(&text.replace(&note, &"d".repeat(64)), &selection)
            .is_err()
    );
    assert!(
        used.verify(&text.replace("dispatch=qa", "dispatch=other"), &selection)
            .is_err()
    );
    assert!(usage(root, &selection, &text.replace("failed", "complete")).is_err());
}
