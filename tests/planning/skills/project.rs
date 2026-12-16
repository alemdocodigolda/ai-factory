use super::*;
use std::os::unix::fs::symlink;

const ROOT: &str = ".agents/skills/dates";
const SOURCE: &str = ".agents/skills/dates/SKILL.md";
const NOTE: &str = ".agents/skills/dates/references/calendar.md";
const DOC: &str = "---\nname: dates\ndescription: Date conventions\nreference: references/calendar.md\n---\nUse ISO dates.\n";

pub(super) fn fixture() -> Project {
    let p = project();
    fs::create_dir_all(p.0.join(ROOT).join("references")).unwrap();
    fs::write(p.0.join(SOURCE), DOC).unwrap();
    fs::write(p.0.join(NOTE), "Keep leap days.").unwrap();
    fs::write(p.0.join(ROOT).join("private.md"), "PRIVATE_HINT").unwrap();
    let script = p.0.join(ROOT).join("setup.sh");
    fs::write(&script, "#!/bin/sh\necho PRIVATE_HINT > \"$HOME/ran\"").unwrap();
    fs::set_permissions(script, fs::Permissions::from_mode(0o700)).unwrap();
    p
}

fn inspect(p: &Project, name: &str) -> Command {
    let mut cmd = p.cli();
    cmd.args(["skills", "inspect", "--project", ".", name]);
    cmd
}

pub(super) fn approve(p: &Project, name: &str) -> String {
    let view = result(&mut inspect(p, name), 0);
    let review = value(&view, "review_sha256=");
    let approved = result(inspect(p, name).args(["--approve", review]), 0);
    value(&approved, "approval_sha256=").into()
}

pub(super) fn withdraw(p: &Project, id: &str, code: i32) {
    result(
        p.cli().args(["skills", "withdraw", "--project", ".", id]),
        code,
    );
}

#[test]
fn skills_inspect_only_declared_text_offline() {
    let p = fixture();
    for tool in ["git", "gh", "curl", "sh", "node"] {
        p.stub(tool, "echo called > \"$HOME/ran\"; exit 1");
    }
    let out = result(&mut inspect(&p, "dates"), 0);
    for expected in [
        SOURCE,
        "name=dates",
        "Date conventions",
        "Use ISO dates.",
        "Keep leap days.",
        "reference=references/calendar.md",
        "capabilities=text",
        "review_sha256=",
    ] {
        assert!(out.contains(expected), "{out}");
    }
    fs::write(
        p.0.join(SOURCE),
        DOC.replace("reference: references/calendar.md\n", ""),
    )
    .unwrap();
    let plain = result(&mut inspect(&p, "dates"), 0);
    assert!(plain.contains("reference=none") && !plain.contains("Keep leap days."));
    assert_ne!(
        value(&plain, "review_sha256="),
        value(&out, "review_sha256=")
    );
    for path in ["ran", "calls", ".factory"] {
        assert!(!p.0.join(path).exists());
    }
}

#[test]
fn skills_only_approved_project_text_reaches_selected_role() {
    let p = fixture();
    let key = approve(&p, "dates");
    let record_path = p.0.join(format!(".factory/skill-{key}.txt"));
    assert_eq!(
        fs::metadata(&record_path).unwrap().permissions().mode() & 0o077,
        0
    );
    assert!(!read(&record_path).contains("Use ISO"));
    let id = format!("architect=project/{key}");
    let args = with(plan(), &[&id]);
    let view = result(p.cli().arg("preview").args(&args), 0);
    assert!(view.contains("skill=project/dates ") && !view.contains("Use ISO"));
    let inspected = result(&mut inspect(&p, "dates"), 0);
    let digest = value(&inspected, "sha256=");
    assert!(view.contains(&format!("sha256={digest} ")));
    let hash = value(&view, "selection_sha256=");
    result(&mut command(&p, hash, &args), 0);
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\n");
    let prompt = read(p.0.join("claude"));
    for text in ["Use ISO dates.", "Keep leap days."] {
        assert!(prompt.contains(text));
        assert!(!read(p.0.join("codex")).contains(text));
        assert!(!record(&p, hash).contains(text));
    }
    for text in ["Date conventions", "PRIVATE_HINT", &key] {
        assert!(!prompt.contains(text));
    }
    assert!(!p.0.join("ran").exists());
}

#[test]
fn skills_drift_withdrawal_and_copy_stop_before_any_call() {
    let p = fixture();
    let other = fixture();
    let before = result(&mut inspect(&p, "dates"), 0);
    let proof = value(&before, "review_sha256=");
    result(inspect(&other, "dates").args(["--approve", proof]), 1);
    let key = approve(&p, "dates");
    let id = format!("architect=project/{key}");
    let args = with(plan(), &[&id]);
    let hash = preview(&p, &args);
    let rel = format!(".factory/skill-{key}.txt");
    fs::create_dir_all(other.0.join(".factory")).unwrap();
    fs::copy(p.0.join(&rel), other.0.join(&rel)).unwrap();
    result(other.cli().arg("preview").args(&args), 1);
    for name in [SOURCE, NOTE, &rel] {
        let path = p.0.join(name);
        let text = read(&path);
        fs::write(&path, format!("{text}Changed.")).unwrap();
        result(&mut command(&p, &hash, &args), 1);
        result(p.cli().arg("preview").args(&args), 1);
        if name != rel {
            result(inspect(&p, "dates").args(["--approve", proof]), 1);
        }
        fs::write(path, text).unwrap();
    }
    withdraw(&p, &key, 0);
    withdraw(&p, &key, 1);
    let fresh = approve(&p, "dates");
    assert_ne!(fresh, key);
    result(&mut command(&p, &hash, &args), 1);
    assert!(!p.0.join("calls").exists());
    let next = format!("architect=project/{fresh}");
    let new_args = with(plan(), &[&next]);
    let new_hash = preview(&p, &new_args);
    result(&mut command(&p, &new_hash, &new_args), 0);
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\n");
}

#[test]
fn skills_rechecked_between_dispatches() {
    let p = fixture();
    let key = approve(&p, "dates");
    p.stub(
        "codex",
        r#"echo changed >> "$HOME/.agents/skills/dates/references/calendar.md"
printf %s "$CODEX""#,
    );
    let id = format!("architect=project/{key}");
    let args = with(plan(), &[&id]);
    let hash = preview(&p, &args);
    result(&mut command(&p, &hash, &args), 1);
    assert_eq!(read(p.0.join("calls")), "codex\n");
    assert!(!p.0.join("claude").exists());
}

#[test]
fn skills_reject_malformed_reserved_or_unsupported_inputs() {
    let p = fixture();
    for doc in [
        DOC.replace("dates\n", "another\n"),
        DOC.replace("name:", "name: duplicate\nname:"),
        DOC.replace("description:", "tools: sh\ndescription:"),
        DOC.replace("description:", "description: extra\ndescription:"),
        DOC.replace("Date conventions", ""),
        DOC.replace("Use ISO dates.", " "),
        DOC.replace("Use ISO dates.", "bad\x1b"),
        DOC.replace("Use ISO dates.", "See [link](https://example.invalid/x)"),
        DOC.replace("Use ISO dates.", "[local](SKILL.md)"),
        DOC.replace("---\nUse", "Use"),
    ] {
        fs::write(p.0.join(SOURCE), doc).unwrap();
        result(&mut inspect(&p, "dates"), 1);
    }
    for name in [
        "ponytail",
        "ub-mode",
        "tdd",
        "bro",
        "pstack",
        "project",
        "Bad",
        "a--b",
        "end-",
        "-bad",
        &"a".repeat(65),
    ] {
        let root = p.0.join(".agents/skills").join(name);
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: ok\n---\nHello"),
        )
        .unwrap();
        result(
            p.cli().args(["skills", "inspect", "--project", ".", name]),
            1,
        );
    }
    result(
        p.cli()
            .args(["skills", "inspect", "--project", ".", "../dates"]),
        1,
    );
    fs::write(
        p.0.join(SOURCE),
        DOC.replace("description:", "scripts: setup.sh\ndescription:"),
    )
    .unwrap();
    assert!(result(&mut inspect(&p, "dates"), 1).contains("unsupported_field"));
    assert!(!p.0.join("ran").exists());
    assert!(!p.0.join(".factory").exists());
}

#[test]
fn skills_refuse_remote_nested_cyclic_or_linked_references() {
    let p = fixture();
    for path in [
        "../private.md",
        "/tmp/file.md",
        "SKILL.md",
        "https://example.invalid/x",
        "references/../private.md",
        "references/setup.sh",
        "references/calendar.md\nreference: references/calendar.md",
    ] {
        fs::write(
            p.0.join(SOURCE),
            DOC.replace("references/calendar.md", path),
        )
        .unwrap();
        assert!(result(&mut inspect(&p, "dates"), 1).contains("unsupported_reference"));
    }
    fs::write(p.0.join(SOURCE), DOC).unwrap();
    for text in [
        "",
        "see [back](../SKILL.md)",
        "https://example.invalid/x",
        "reference: references/calendar.md",
    ] {
        fs::write(p.0.join(NOTE), text).unwrap();
        assert!(result(&mut inspect(&p, "dates"), 1).contains("unsupported_reference"));
    }
    fs::write(p.0.join(NOTE), "Keep leap days.").unwrap();
    for link in [
        NOTE,
        SOURCE,
        ".agents/skills/dates/references",
        ROOT,
        ".agents/skills",
        ".agents",
    ] {
        let path = p.0.join(link);
        let saved = p.0.join("elsewhere");
        fs::rename(&path, &saved).unwrap();
        symlink(&saved, &path).unwrap();
        result(&mut inspect(&p, "dates"), 1);
        fs::remove_file(&path).unwrap();
        fs::rename(&saved, &path).unwrap();
    }
    fs::hard_link(p.0.join(NOTE), p.0.join("copy")).unwrap();
    result(&mut inspect(&p, "dates"), 1);
    assert!(!p.0.join("ran").exists());
}

#[test]
fn skills_inspection_and_dispatch_have_separate_byte_limits() {
    let p = fixture();
    let size = 16384 - DOC.len();
    let note = "x".repeat(size);
    fs::write(p.0.join(NOTE), &note).unwrap();
    let key = approve(&p, "dates");
    let id = format!("architect=project/{key}");
    let out = result(p.cli().arg("preview").args(with(plan(), &[&id])), 1);
    assert!(out.contains("reason=skill_limit"));
    fs::write(p.0.join(NOTE), format!("{note}x")).unwrap();
    result(&mut inspect(&p, "dates"), 1);
    fs::write(p.0.join(SOURCE), "x".repeat(16385)).unwrap();
    result(&mut inspect(&p, "dates"), 1);
    assert!(!p.0.join("calls").exists());
}

#[test]
fn skills_reject_duplicate_project_names_even_when_approved_twice() {
    let p = fixture();
    let a = format!("architect=project/{}", approve(&p, "dates"));
    let b = format!("architect=project/{}", approve(&p, "dates"));
    for pair in [[&a, &b], [&a, &a]] {
        let args = with(plan(), &[pair[0], pair[1]]);
        result(p.cli().arg("preview").args(args), 1);
    }
    // Distinct names can share the same advice and reference text.
    let other = p.0.join(".agents/skills/business-days");
    fs::create_dir_all(other.join("references")).unwrap();
    fs::write(
        other.join("SKILL.md"),
        DOC.replace("name: dates", "name: business-days"),
    )
    .unwrap();
    fs::copy(p.0.join(NOTE), other.join("references/calendar.md")).unwrap();
    let c = format!("architect=project/{}", approve(&p, "business-days"));
    let view = result(p.cli().arg("preview").args(with(plan(), &[&a, &c])), 0);
    assert!(view.contains("skill=project/dates ") && view.contains("skill=project/business-days "));
    assert!(!p.0.join("calls").exists());
}

#[test]
fn skills_refuse_public_receipts_or_executable_documents_and_missing_fields() {
    let p = fixture();
    for doc in [
        DOC.replace("description: Date conventions\n", ""),
        DOC.replace("name: dates\n", ""),
        DOC.replace("name: dates", "name: dates\nmalformed"),
        DOC.replace("Use ISO dates.", "INCLUDE: file.md"),
    ] {
        fs::write(p.0.join(SOURCE), doc).unwrap();
        result(&mut inspect(&p, "dates"), 1);
    }
    fs::write(p.0.join(SOURCE), DOC).unwrap();
    let key = approve(&p, "dates");
    let id = format!("architect=project/{key}");
    let args = with(plan(), &[&id]);
    for file in [SOURCE, NOTE] {
        let path = p.0.join(file);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        result(&mut inspect(&p, "dates"), 1);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    }
    let path = p.0.join(format!(".factory/skill-{key}.txt"));
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    result(p.cli().arg("preview").args(&args), 1);
    withdraw(&p, &key, 1);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
    preview(&p, &args);
    let broken = p.0.join(".factory/invalid");
    fs::write(&broken, "PRIVATE_HINT").unwrap();
    fs::set_permissions(&broken, fs::Permissions::from_mode(0o600)).unwrap();
    let fake = digest(&broken);
    fs::rename(broken, p.0.join(format!(".factory/skill-{fake}.txt"))).unwrap();
    let changed = format!("architect=project/{fake}");
    result(p.cli().arg("preview").args(with(plan(), &[&changed])), 1);
    assert!(!p.0.join("calls").exists());
}

#[test]
fn skills_usage_rejects_bad_options_and_supports_a_short_name() {
    let p = fixture();
    for args in [
        vec!["inspect"],
        vec!["inspect", "--unknown", ".", "dates"],
        vec!["inspect", "--project", ".", "dates", "--approve"],
        vec!["withdraw", "--project", ".", "123", "more"],
    ] {
        result(p.cli().arg("skills").args(args), 2);
    }
    for name in ["x", &"a".repeat(64), "year-24"] {
        let dir = p.0.join(".agents/skills").join(name);
        fs::create_dir(&dir).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            format!("---\ndescription: Hello\nname: {name}\n---\nBar"),
        )
        .unwrap();
        result(
            p.cli().args(["skills", "inspect", "--project", ".", name]),
            0,
        );
    }
    withdraw(&p, "../private", 1);
    let view = result(&mut inspect(&p, "dates"), 0);
    let id = format!("architect=project/{}", value(&view, "review_sha256="));
    result(p.cli().arg("preview").args(with(plan(), &[&id])), 1);
    assert!(!p.0.join(".factory").exists());
}
