use super::*;

const BOTH: &str = "codex@OpenAI,claude@Anthropic";

fn request() -> Vec<&'static str> {
    vec![
        "interrogate",
        "--max-calls",
        "2",
        "--slots",
        "2",
        "--allow",
        BOTH,
        "--limit",
        BOTH,
        "--project",
        ".",
        "--run",
        RUN,
        "--criteria",
        "criteria",
        "--team",
        "left",
        "--preset",
        "default",
    ]
}

fn setup() -> Fixture {
    let f = Fixture::new();
    fs::write(
        f.0.join("left"),
        "engineer dev codex\nreviewer first codex\n",
    )
    .unwrap();
    let criteria = f.0.join("criteria");
    fs::write(
        &criteria,
        "CA-01 Handle empty input\nCA-02 Maintain order\n",
    )
    .unwrap();
    fs::set_permissions(criteria, fs::Permissions::from_mode(0o600)).unwrap();
    for agent in ["codex", "claude"] {
        f.stub(
            agent,
            r#"
input=$(/bin/cat)
case "$input" in
    *"seat=a"*) seat=a;;
    *"seat=b"*) seat=b;;
    *) exit 20;;
esac
echo "$seat $0" >> "$HOME/calls"
printf '%s' "$input" > "$HOME/input-$seat"
if [ "$seat" = a ]; then printf '%s' "$FIRST"; else printf '%s' "$SECOND"; fi
"#,
        );
    }
    f
}

fn cli(f: &Fixture) -> Command {
    let mut c = f.command(env!("CARGO_BIN_EXE_factory"));
    c.env("FIRST", "CLEAR").env("SECOND", "CLEAR");
    c
}

fn run(c: &mut Command, code: i32) -> String {
    let out = c.output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    for raw in [
        "CA-01",
        "export const",
        "hidden first",
        "hidden second",
        "PRIVATE",
    ] {
        assert!(!text.contains(raw));
    }
    assert_eq!(out.status.code(), Some(code), "{text}");
    text
}

fn preview(f: &Fixture, args: &[&str]) -> String {
    let out = run(cli(f).arg("preview").args(args), 0);
    for marker in [
        "stage=interrogate",
        "calls=2",
        "scope=diff,criteria",
        "model_diversity=unverified",
        "same_model_possible",
    ] {
        assert!(out.contains(marker), "{out}");
    }
    out.lines()
        .find_map(|x| x.strip_prefix("selection_sha256="))
        .unwrap()
        .to_owned()
}

fn select(f: &Fixture, args: &[&str], hash: &str) -> Command {
    let mut c = cli(f);
    c.args(["select", "--approve", hash]).args(args);
    c
}

fn record(f: &Fixture, hash: &str, ext: &str) -> String {
    let p = f.0.join(format!(".factory/interrogate-{hash}.{ext}"));
    assert_eq!(
        fs::metadata(&p).unwrap().permissions().mode() & 0o777,
        0o600
    );
    fs::read_to_string(p).unwrap()
}

fn attempt(f: &Fixture) -> PathBuf {
    f.0.join(".factory").join(RUN)
}

#[test]
fn interrogate_groups_shared_risks_and_keeps_disagreements_and_unsupported_claims() {
    let f = setup();
    let args = request();
    let original = fs::read(attempt(&f).join("report.txt")).unwrap();
    let hash = preview(&f, &args);
    assert!(!f.0.join("calls").exists());
    let shared =
        "RISK\tsrc/a.mjs:1\tempty list yields two\texport const a = 2;\treturn zero when empty";
    let disputed = "src/a.mjs:1\tduplicate values\texport const a = 2;";
    let first = format!(
        "{shared}\nRISK\tsrc/a.mjs:1\tone item\texport const a = 2;\tcount the item\nRISK\t{disputed}\thidden first\nRISK\tsrc/a.mjs:1\tthree items\tmissing proof\tcheck count"
    );
    let second = format!("{shared}\nDISPUTE\t{disputed}\thidden second");
    let done = run(
        select(&f, &args, &hash)
            .env("FIRST", first)
            .env("SECOND", second),
        0,
    );
    assert!(done.contains("coverage=complete calls_started=2"));
    let a = fs::read_to_string(f.0.join("input-a")).unwrap();
    let b = fs::read_to_string(f.0.join("input-b")).unwrap();
    for text in [&a, &b] {
        assert!(text.contains(PATCH.trim_end()));
        assert!(text.contains("CA-01 Handle empty input\nCA-02 Maintain order"));
        assert!(!text.contains("hidden first") && !text.contains("hidden second"));
        assert!(!text.contains("tests/a.test") && !text.contains("team/tool"));
        assert!(text.contains("Never delegate"));
    }
    assert_eq!(
        a.split_once("Criteria:\n").unwrap().1,
        b.split_once("Criteria:\n").unwrap().1
    );
    let summary = record(&f, &hash, "txt");
    for marker in [
        "advisory",
        "shared",
        "src/a.mjs:1",
        "return zero when empty",
        "disagreement",
        "finding=single\tsrc/a.mjs:1\tone item",
        "hidden first",
        "hidden second",
        "unsupported",
        "missing proof",
    ] {
        assert!(summary.contains(marker), "{summary}");
    }
    assert_eq!(summary.matches("empty list yields two").count(), 1);
    let receipt = record(&f, &hash, "tsv");
    for marker in [
        "provider=OpenAI model=unknown",
        "provider=Anthropic model=unknown",
        "model_diversity=unverified",
    ] {
        assert!(
            receipt
                .lines()
                .any(|line| !line.starts_with("preview_") && line.contains(marker)),
            "{receipt}"
        );
    }
    assert!(!receipt.contains("hidden first"));
    assert_eq!(fs::read(attempt(&f).join("report.txt")).unwrap(), original);
    assert!(!attempt(&f).join("decision.txt").exists());
    assert_eq!(
        fs::read_to_string(attempt(&f).join("change.patch")).unwrap(),
        PATCH
    );
    run(&mut select(&f, &args, &hash), 1);
    assert_eq!(
        fs::read_to_string(f.0.join("calls"))
            .unwrap()
            .lines()
            .count(),
        2
    );
}

fn structured(model: &str) -> String {
    format!(
        r#"{{"type":"result","subtype":"success","is_error":false,"result":"CLEAR","modelUsage":{{"{model}":{{}}}}}}"#
    )
}

#[test]
fn interrogate_model_diversity_needs_two_distinct_verified_ids() {
    let f = setup();
    let mut args = request();
    args[15] = "--preset";
    args[16] = "default";
    args[4] = "1";
    args.splice(9..9, ["--attempt", "same"]);
    for (attempt, second, expected) in [
        ("same", "claude-sonnet-4-6", "same"),
        ("different", "claude-opus-4-6", "verified"),
        ("unknown", "claude-opus-9-9", "unverified"),
    ] {
        args[10] = attempt;
        let out = run(
            cli(&f)
                .arg("preview")
                .args(&args)
                .env("FACTORY_USAGE", "structured"),
            0,
        );
        let hash = out
            .lines()
            .find_map(|l| l.strip_prefix("selection_sha256="))
            .unwrap();
        run(
            select(&f, &args, hash)
                .env("FACTORY_USAGE", "structured")
                .env("FIRST", structured("claude-sonnet-4-6"))
                .env("SECOND", structured(second)),
            0,
        );
        let log = record(&f, hash, "tsv");
        assert!(
            log.lines()
                .any(|line| line.starts_with(&format!("model_diversity={expected}"))),
            "{log}"
        );
        assert!(log.contains("provider=Anthropic model=claude-sonnet-4-6"));
        assert!(!log.contains("claude-opus-9-9"));
        if expected == "same" {
            assert!(log.contains("model_diversity=same warning=same_model"));
        }
        assert!(!f.0.join(".factory").join(RUN).join("decision.txt").exists());
        let summary = record(&f, hash, "txt");
        assert!(summary.contains("CLEAR") && summary.contains("advisory"));
    }
}

#[test]
fn interrogate_refuses_unapproved_or_stale_reviews_before_dispatch() {
    let f = setup();
    let args = request();
    let hash = preview(&f, &args);
    for (pos, value) in [
        (2, "1"),
        (2, "3"),
        (6, "codex@OpenAI"),
        (8, "claude@Anthropic"),
        (13, "--file"),
        (18, "missing"),
    ] {
        let mut changed = args.clone();
        changed[pos] = value;
        run(cli(&f).arg("preview").args(&changed), 1);
        run(&mut select(&f, &changed, &hash), 1);
    }
    run(cli(&f).arg("preview").args(&args[..17]), 1);
    let criteria = f.0.join("criteria");
    let original = fs::read(&criteria).unwrap();
    fs::write(&criteria, "Different criterion\n").unwrap();
    run(&mut select(&f, &args, &hash), 1);
    fs::write(&criteria, original).unwrap();
    fs::write(attempt(&f).join("change.patch"), format!("{PATCH}changed")).unwrap();
    run(&mut select(&f, &args, &hash), 1);
    assert!(!f.0.join("calls").exists());
}

#[test]
fn interrogate_cannot_override_failed_gates_or_declined_human_review() {
    use std::os::unix::fs::MetadataExt;
    let f = setup();
    let args = request();
    let hash = preview(&f, &args);
    let dir = attempt(&f);
    let path = dir.join("report.txt");
    let report = fs::read_to_string(&path).unwrap();
    for (before, after) in [
        ("review=approved", "review=rejected"),
        ("state=review_required", "state=failed"),
        ("candidate_satisfied=true", "candidate_satisfied=false"),
        ("review=approved", "review=approved\nsecurity_required=true"),
        ("candidate_passed=1", "candidate_passed=0"),
    ] {
        fs::write(&path, report.replace(before, after)).unwrap();
        run(cli(&f).arg("preview").args(&args), 1);
        run(&mut select(&f, &args, &hash), 1);
    }
    fs::write(&path, &report).unwrap();
    let meta = dir.metadata().unwrap();
    let proof = f.0.join("decline");
    fs::write(
        &proof,
        format!(
            "{} {} {RUN} review decline\n{report}",
            meta.dev(),
            meta.ino()
        ),
    )
    .unwrap();
    let token = checked(f.command("/usr/bin/shasum").args(["-a", "256"]).arg(proof));
    fs::write(
        dir.join("decision.txt"),
        format!("{RUN} review decline {}\n", &token[..64]),
    )
    .unwrap();
    run(cli(&f).arg("preview").args(&args), 1);
    run(&mut select(&f, &args, &hash), 1);
    assert!(!f.0.join("calls").exists());
}

#[test]
fn interrogate_discloses_a_refusal_or_invalid_result_without_extra_calls() {
    let f = setup();
    let mut args = request();
    args[4] = "1";
    let hash = preview(&f, &args);
    let done = run(select(&f, &args, &hash).env("FIRST", "REQUEST_CHANGES"), 1);
    assert!(done.contains("coverage=incomplete calls_started=1"));
    assert!(record(&f, &hash, "tsv").contains("status=refused"));
    args[4] = "2";
    let hash = preview(&f, &args);
    let done = run(select(&f, &args, &hash).env("SECOND", "APPROVE"), 1);
    assert!(done.contains("coverage=incomplete calls_started=2"));
    assert!(record(&f, &hash, "tsv").contains("status=invalid_result"));
    assert!(
        !f.0.join(format!(".factory/interrogate-{hash}.txt"))
            .exists()
    );
}

#[test]
fn interrogate_needs_private_criteria_and_both_reviewers() {
    let f = setup();
    let args = request();
    let file = f.0.join("criteria");
    let full = format!("{}\n", "é".repeat(999) + "x");
    fs::write(&file, &full).unwrap();
    let approval = preview(&f, &args);
    for input in ["\n", "blank\n\n", "bad\tcriteria\n", &format!("x{full}")] {
        fs::write(&file, input).unwrap();
        run(cli(&f).arg("preview").args(&args), 1);
    }
    fs::write(&file, &full).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    run(cli(&f).arg("preview").args(&args), 1);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(f.0.join("left"), "engineer dev codex\n").unwrap();
    run(&mut select(&f, &args, &approval), 1);
    assert!(!f.0.join("calls").exists());
}

#[test]
fn interrogate_marks_unproven_claims_and_keeps_a_single_opinion_visible() {
    let f = setup();
    let args = request();
    let hash = preview(&f, &args);
    let row = "RISK\tsrc/a.mjs:1\tcase\texport const a = 2;\tchange";
    let proposal = [
        row.to_string(),
        row.to_string(),
        row.replace(":1", ":0"),
        row.replace("src/a", "src/b"),
        row.replace("= 2;", "= 1;"),
        row.replace("change", "-"),
    ]
    .join("\n");
    run(select(&f, &args, &hash).env("FIRST", proposal), 0);
    let review = record(&f, &hash, "txt");
    assert_eq!(review.matches("unsupported\t").count(), 4, "{review}");
    assert_eq!(review.matches("finding=single").count(), 1, "{review}");
    assert!(review.contains("seat=b CLEAR"));
    assert_eq!(review.matches("a\tRISK\texport const").count(), 1);
}

#[test]
fn interrogate_stale_diff_blocks_the_second_reviewer() {
    let f = setup();
    f.stub(
        "codex",
        &format!("/bin/cat >/dev/null\n: > \"$HOME/.factory/{RUN}/change.patch\"\nprintf CLEAR"),
    );
    let mut args = request();
    args[4] = "1";
    let hash = preview(&f, &args);
    let status = run(&mut select(&f, &args, &hash), 1);
    assert!(status.contains("coverage=incomplete calls_started=1"));
    let log = record(&f, &hash, "tsv");
    assert!(
        log.lines()
            .any(|row| row == "seat=b started=0 status=ineligible"),
        "{log}"
    );
    assert!(!f.0.join("input-b").exists());
}
