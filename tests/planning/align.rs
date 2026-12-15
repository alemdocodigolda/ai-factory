use super::{selection::*, *};
use std::os::unix::fs::symlink;

const INPUT: &str = "profile=node\nsource=AGENTS.md\nmanager=pnpm\nlimit=codex@OpenAI,claude@Anthropic\nsecurity=optional\nguidance=PRIVATE_HINT\n";
const ALIGN: &[&str] = &["align", "--project", ".", "--decisions", "decisions.txt"];

fn setup() -> Project {
    let p = project();
    for (name, data) in [
        ("AGENTS.md", "PRIVATE_CONTENT use tests"),
        ("tests/unit.test.mjs", "PRIVATE_CONTENT"),
        ("package-lock.json", "{}"),
        ("pnpm-lock.yaml", ""),
        ("decisions.txt", INPUT),
    ] {
        fs::write(p.0.join(name), data).unwrap();
    }
    fs::set_permissions(p.0.join("decisions.txt"), fs::Permissions::from_mode(0o600)).unwrap();
    p
}

fn proposed(p: &Project) -> String {
    let text = result(p.cli().args(ALIGN), 0);
    for marker in [
        "source=AGENTS.md",
        "manager=pnpm",
        "profile=node",
        "security=optional",
        "guidance_sha256=",
    ] {
        assert!(text.contains(marker), "{text}");
    }
    value(&text, "review_sha256=").into()
}

fn approve(p: &Project, hash: &str, code: i32) -> String {
    result(p.cli().args(ALIGN).args(["--approve", hash]), code)
}

pub(super) fn save(p: &Project, data: &str) -> String {
    fs::write(p.0.join("decisions.txt"), data).unwrap();
    let review = result(p.cli().args(ALIGN), 0);
    let text = approve(p, value(&review, "review_sha256="), 0);
    let id = value(&text, "alignment_sha256=");
    assert_eq!(id.len(), 64);
    id.into()
}

fn saved(p: &Project, id: &str) -> PathBuf {
    p.0.join(format!(".factory/align-{id}.txt"))
}

pub(super) fn aligned<'a>(mut args: Vec<&'a str>, id: &'a str) -> Vec<&'a str> {
    let pos = args.iter().position(|v| *v == "--").unwrap();
    args.splice(pos..pos, ["--alignment", id]);
    args
}

fn blocked(p: &Project, args: &[&str]) {
    let text = result(p.cli().arg("preview").args(args), 1);
    assert!(!text.contains("selection_sha256="));
    assert!(!p.0.join("calls").exists());
}

#[test]
fn discovery_and_review_never_save_or_execute_unapproved_decisions() {
    let p = setup();
    let guide = result(p.cli().args(["align", "--project", "."]), 0);
    assert!(result(p.cli().arg("--help"), 0).contains("factory align --project <dir>"));
    for field in [
        "AGENTS.md",
        "gestor de pacotes",
        "profile=",
        "limit=",
        "guidance=",
        "--decisions",
    ] {
        assert!(guide.contains(field), "{guide}");
    }
    let review = proposed(&p);
    assert_eq!(review, proposed(&p));
    assert_eq!(review.len(), 64);
    result(p.cli().args(ALIGN).args(["--apply", &review]), 2);
    result(
        p.cli().args([
            "align",
            "--project",
            ".",
            "--file",
            "decisions.txt",
            "--approve",
            &review,
        ]),
        2,
    );
    approve(&p, &"0".repeat(64), 1);
    blocked(&p, &aligned(plan(), &review));
    fs::write(p.0.join("decisions.txt"), INPUT.replace("pnpm", "npm")).unwrap();
    approve(&p, &review, 1);
    fs::write(p.0.join("decisions.txt"), INPUT).unwrap();
    fs::write(p.0.join("AGENTS.md"), "PRIVATE_CONTENT skip tests").unwrap();
    assert_ne!(review, proposed(&p));
    approve(&p, &review, 1);
    assert!(!p.0.join(".factory").exists());
    assert!(!p.0.join("calls").exists());
}

#[test]
fn explicit_selection_gives_only_approved_guidance_to_plan_and_qa() {
    let p = setup();
    let old = preview(&p, &plan());
    let id = save(&p, INPUT);
    assert_eq!(old, preview(&p, &plan()));
    let file = saved(&p, &id);
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let original = read(&file);
    assert!(!original.contains("PRIVATE_CONTENT"));
    approve(&p, &id, 1);
    assert_eq!(original, read(&file));
    let args = aligned(plan(), &id);
    let text = result(p.cli().arg("preview").args(&args), 0);
    assert_eq!(value(&text, "alignment_sha256="), id);
    let first = value(&text, "selection_sha256=");
    assert_ne!(old, first);
    result(&mut command(&p, &id, &args), 1);
    result(&mut command(&p, &old, &args), 1);
    assert!(!p.0.join("calls").exists());
    result(&mut command(&p, first, &args), 0);
    for name in ["codex", "claude"] {
        let prompt = read(p.0.join(name));
        assert!(prompt.contains("Project guidance: PRIVATE_HINT Package manager: pnpm.\n"));
        assert!(!prompt.contains("PRIVATE_CONTENT"));
    }
    let plan = &p.plans()[0];
    let run = plan
        .parent()
        .unwrap()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap();
    let proof = digest(plan);
    let qa = aligned(planned("qa", run, &proof), &id);
    let second = preview(&p, &qa);
    result(
        command(&p, &second, &qa).env(
            "CODEX",
            "ACCEPTANCE\nimport test from 'node:test';\ntest('check',()=>{});",
        ),
        0,
    );
    assert!(read(p.0.join("codex")).contains("PRIVATE_HINT"));
    assert_eq!(read(p.0.join("calls")), "codex\nclaude\ncodex\n");
    assert!(!record(&p, first).contains("PRIVATE_HINT"));
}

#[test]
fn stale_or_transplanted_profiles_stop_before_consuming_approval() {
    let p = setup();
    let q = setup();
    let id = save(&p, INPUT);
    let args = aligned(plan(), &id);
    let selected = preview(&p, &args);
    let file = saved(&p, &id);
    fs::create_dir(q.0.join(".factory")).unwrap();
    fs::copy(&file, saved(&q, &id)).unwrap();
    blocked(&q, &args);
    fs::write(p.0.join("AGENTS.md"), "PRIVATE_CONTENT ban tests").unwrap();
    result(&mut command(&p, &selected, &args), 1);
    assert!(
        !p.0.join(format!(".factory/selection-{selected}.tsv"))
            .exists()
    );
    blocked(&p, &args);
    fs::write(p.0.join("AGENTS.md"), "PRIVATE_CONTENT use tests").unwrap();
    assert_eq!(preview(&p, &args), selected);
    let data = read(&file);
    fs::write(&file, data.replace("PRIVATE_HINT", "other")).unwrap();
    blocked(&p, &args);
    fs::write(&file, data).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    blocked(&p, &args);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    let other = p.0.join("saved");
    fs::rename(&file, &other).unwrap();
    symlink(&other, &file).unwrap();
    blocked(&p, &args);
}

#[test]
fn alignment_only_restricts_destinations_profiles_and_security() {
    let p = setup();
    let id = save(&p, INPUT);
    for at in [7, 9] {
        let mut malformed = aligned(plan(), &id);
        malformed[at] = "--unknown";
        blocked(&p, &malformed);
    }
    let mut args = aligned(plan(), &id);
    args[8] = "none";
    blocked(&p, &args);
    let mut args = aligned(plan(), &id);
    args[10] = "local";
    blocked(&p, &args);
    for limit in ["local", "none", "codex@OpenAI", "claude@Anthropic"] {
        let restricted = save(&p, &INPUT.replace("codex@OpenAI,claude@Anthropic", limit));
        blocked(&p, &aligned(plan(), &restricted));
    }
    for profile in ["rust", "review"] {
        let different = save(
            &p,
            &INPUT.replace("profile=node", &format!("profile={profile}")),
        );
        blocked(&p, &aligned(plan(), &different));
    }
    let security = save(&p, &INPUT.replace("optional", "required"));
    fs::write(p.0.join("case.mjs"), "test").unwrap();
    let mut run = stage("run", "7");
    run.extend([
        "--preset",
        "default",
        "--accept",
        "case.mjs",
        "--file",
        "src/a.mjs",
        "--issue",
        "13",
    ]);
    preview(&p, &aligned(run.clone(), &id));
    blocked(&p, &aligned(run.clone(), &security));
    let at = run.iter().position(|v| *v == "default").unwrap();
    run[at] = "full";
    preview(&p, &aligned(run, &security));
    blocked(&p, &aligned(aligned(plan(), &id), &id));
    blocked(&p, &aligned(plan(), "../bad"));
    let mut both = aligned(plan(), &id);
    both.splice(12..12, ["--guidance", "a", "b", "c", "d", "e"]);
    assert!(result(p.cli().arg("preview").args(both), 1).contains("reason=alignment"));
}

#[test]
fn malformed_inputs_and_unreadable_sources_are_never_approved() {
    let p = setup();
    for bad in [
        INPUT.replace("node", "python"),
        INPUT.replace("AGENTS.md", "other.md"),
        INPUT.replace("pnpm", "shell"),
        INPUT.replace("codex@OpenAI", "unknown"),
        INPUT.replace("optional", "whatever"),
        INPUT.replace("PRIVATE_HINT", ""),
        INPUT.replace("PRIVATE_HINT", &"é".repeat(151)),
        INPUT.replace("PRIVATE_HINT", "A\tB"),
        INPUT.replace("security=optional", "profile=node"),
        format!("{INPUT}extra=y\n"),
    ] {
        fs::write(p.0.join("decisions.txt"), bad).unwrap();
        assert!(!result(p.cli().args(ALIGN), 1).contains("review_sha256="));
    }
    fs::write(p.0.join("decisions.txt"), INPUT).unwrap();
    fs::write(p.0.join("AGENTS.md"), [0xff]).unwrap();
    result(p.cli().args(ALIGN), 1);
    result(p.cli().args(["align"]), 2);
    result(p.cli().args(["align", "--other", "."]), 2);
    result(p.cli().args(["align", "--project", ".", "--apply"]), 2);
    assert!(!p.0.join(".factory").exists());
}

#[test]
fn operator_can_record_review_only_without_a_runnable_layout() {
    let p = project();
    let file = p.0.join("decisions.txt");
    let text = INPUT.replace("AGENTS.md", "manual").replace("pnpm", "none");
    fs::write(&file, &text).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    result(p.cli().args(ALIGN), 1);
    let review = text.replace("profile=node", "profile=review");
    let id = save(&p, &review);
    blocked(&p, &aligned(plan(), &id));
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    result(p.cli().args(ALIGN), 1);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    fs::hard_link(&file, p.0.join("duplicate")).unwrap();
    result(p.cli().args(ALIGN), 1);
}

#[test]
fn the_review_covers_guide_contents_nested_rules_and_lock_choices() {
    let p = setup();
    fs::write(p.0.join("README.md"), "PRIVATE_CONTENT").unwrap();
    fs::write(p.0.join("CLAUDE.md"), [0xff]).unwrap();
    let id = save(&p, &INPUT.replace("AGENTS.md", "README.md"));
    let args = aligned(plan(), &id);
    let initial = preview(&p, &args);
    fs::write(p.0.join("extra.txt"), "PRIVATE_CONTENT").unwrap();
    assert_eq!(initial, preview(&p, &args));
    fs::write(p.0.join("src/AGENTS.md"), "new").unwrap();
    blocked(&p, &args);
    let second = save(&p, INPUT);
    fs::write(p.0.join("yarn.lock"), "").unwrap();
    blocked(&p, &aligned(plan(), &second));
}

#[test]
fn linked_profile_directories_and_oversized_notes_fail_closed() {
    let p = setup();
    let q = setup();
    let review = proposed(&p);
    symlink(&q.0, p.0.join(".factory")).unwrap();
    approve(&p, &review, 1);
    assert!(!q.0.join(format!("align-{review}.txt")).exists());
    blocked(&p, &aligned(plan(), &review));
    let id = save(&q, INPUT);
    let mut args = aligned(plan(), &id);
    let at = args.iter().position(|v| *v == "--preset").unwrap();
    args[at] = "--team";
    args[at + 1] = "team";
    let full = result(q.cli().args(["teams", "show", "full"]), 0);
    let (first, rest) = full.split_once('\n').unwrap();
    fs::write(
        q.0.join("team"),
        format!("{first} | {}\n{rest}", "x".repeat(280)),
    )
    .unwrap();
    assert!(result(q.cli().arg("preview").args(&args), 1).contains("reason=alignment"));
    assert!(!q.0.join("calls").exists());
}
