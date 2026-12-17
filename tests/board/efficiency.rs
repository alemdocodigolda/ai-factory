use super::*;
use std::os::unix::fs::{MetadataExt, PermissionsExt};

const SECOND: &str = "factory.Example124";
const REVIEW: &str = "reviewer\tjudge\tclaude\tAnthropic\t-";
const BUILD: &str = "engineer\tdev\tcodex\tOpenAI\t-";
const QA: &str = "qa\tchecker\tcodex\tOpenAI\t-";

pub(super) fn write(path: &std::path::Path, value: &str) -> String {
    fs::write(path, value).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    let out = Command::new("/usr/bin/shasum")
        .args(["-a", "256"])
        .arg(path)
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()[..64].into()
}

struct Fixture {
    selection: String,
    stages: String,
    usage: String,
    report: String,
}

impl Fixture {
    fn new(profile: &str, short: bool) -> Self {
        let hash = "a".repeat(64);
        let id = if short { SECOND } else { ID };
        let header = format!("v1\trun\t{id}\t-\n");
        let mut selection = format!(
            "format=1\nstage=run\nprofile={profile}\ncontext_sha256={hash}\nchecks_sha256={hash}\nenvironment_sha256={hash}\nmax_calls=4\n"
        );
        let mut stages = format!("{header}begin\tbase\t-\t-\nend\tok\t10\n");
        let mut usage = header.clone();
        let mut report = format!(
            "profile={profile}\nissue=17\nrepository=PRIVATE/project\nbranch=main\nrevision={}\ngoal_sha256={hash}\nfile=src/PRIVATE.rs\nbase_sha256={hash}\nacceptance_sha256={hash}\n",
            "b".repeat(40)
        );
        let roles = if short {
            vec![BUILD, REVIEW]
        } else {
            vec![BUILD, QA, REVIEW]
        };
        for worker in &roles {
            selection += &format!("assignment={worker}\t{hash}\t{hash}\n");
            let (role, rest) = worker.split_once('\t').unwrap();
            report += &format!(
                "{role}={}\n",
                rest.strip_suffix("\t-").unwrap().replace('\t', " ")
            );
        }
        selection += &format!("trace={header}");
        report += "base_passed=5\nbase_satisfied=false\n";
        for worker in roles {
            let fields = worker.split('\t').collect::<Vec<_>>();
            let [role, _, adapter, provider, _] = fields.as_slice() else {
                unreachable!()
            };
            selection += &format!("dispatch={worker}\nclient_status=returned\n");
            stages += &format!("begin\tworker\t{role}\t{adapter}\nend\tok\t20\n");
            usage +=
                &format!("worker\t{role}\t{adapter}\t{provider}\t-\t5\t3\t0\t-\t0.100001\tUSD\n");
            report += &format!("dispatch={role}\n");
            match *role {
                "engineer" => {
                    stages += "begin\tcandidate\t-\t-\nend\tok\t40\n";
                    report += "candidate_passed=5\ncandidate_satisfied=true\n";
                    if profile == "Rust" {
                        report += &format!(
                            "quality_base_sha256={hash}\nquality_candidate_sha256={hash}\nquality_test_sha256={hash}\nquality_functions=1\nquality_coverage=100\nquality_crap_max=2\nquality_duplicates=0\nquality_executed=1\nquality_killed=1\nquality_survived=0\nquality_uncovered=0\nquality=passed\n"
                        );
                    } else {
                        report += "quality=unsupported\n";
                    }
                }
                "qa" => report += "qa_decision=approved\n",
                _ => report += "review=approved\n",
            }
        }
        report += &format!("candidate_sha256={hash}\npatch_sha256={hash}\nstate=review_required\n");
        selection += "state=complete\n";
        Self {
            selection,
            stages,
            usage,
            report,
        }
    }

    fn save(&self, p: &Project, key: &str) -> PathBuf {
        let trace = self
            .stages
            .lines()
            .next()
            .unwrap()
            .split('\t')
            .collect::<Vec<_>>();
        let [_, phase, attempt, plan] = trace.as_slice() else {
            unreachable!()
        };
        let dir =
            p.0.join(".factory")
                .join(if *phase == "qa" { plan } else { attempt });
        fs::create_dir_all(&dir).unwrap();
        let name = if *phase == "qa" {
            format!("qa-{attempt}.tsv")
        } else {
            "stages-v1.tsv".into()
        };
        let stages = write(&dir.join(name), &self.stages);
        let usage = write(&dir.join(format!("usage-{attempt}.tsv")), &self.usage);
        let filename = match *phase {
            "qa" => "review.txt",
            "plan" => "plan.txt",
            _ => "report.txt",
        };
        let output = if self.report.is_empty() {
            "-".into()
        } else {
            write(&dir.join(filename), &self.report)
        };
        let proof =
            format!("stages_sha256={stages}\nusage_sha256={usage}\noutput_sha256={output}\n");
        let field = if self.selection.contains("stop_stage=") {
            "stop_stage="
        } else {
            "state="
        };
        let text = self
            .selection
            .replace("format=1\n", &format!("format=1\nselection_sha256={key}\n"))
            .replace(field, &format!("{proof}{field}"));
        let path = p.0.join(".factory").join(format!("selection-{key}.tsv"));
        write(&path, &text);
        path
    }
}

fn invoke(p: &Project, a: &str, b: &str, exit: i32) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_factory"))
        .current_dir(&p.0)
        .env("PATH", &p.0)
        .args([
            "compare",
            "--project",
            p.0.to_str().unwrap(),
            "--baseline",
            a,
            "--candidate",
            b,
        ])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(!text.contains("PRIVATE"));
    assert!(out.stderr.is_empty());
    assert_eq!(out.status.code(), Some(exit), "{text}");
    text
}

fn pair(p: &Project, a: &Fixture, b: &Fixture) -> String {
    a.save(p, &"a".repeat(64));
    b.save(p, &"b".repeat(64));
    invoke(p, &"a".repeat(64), &"b".repeat(64), 0)
}

#[test]
fn explicit_pair_reports_observed_work_and_keeps_human_acceptance_separate() {
    let p = Project::new();
    let a = Fixture::new("Rust", false);
    let b = Fixture::new("Rust", true);
    for name in ["git", "gh", "codex", "claude", "node", "cargo"] {
        let path = p.0.join(name);
        fs::write(&path, "#!/bin/sh\necho called > called\nexit 1\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let result = pair(&p, &a, &b);
    for marker in [
        "comparison=matched stage=run profile=Rust",
        "changed=qa",
        "ceiling=3 limit=4 calls=3 elapsed_ms=110",
        "ceiling=2 limit=4 calls=2 elapsed_ms=90",
        "ceiling_reduction=1 call_reduction=1 time_reduction_ms=20",
        "cost=0.300003 USD (3/3)",
        "cost=0.200002 USD (2/2)",
        "cost_reduction_pct=33.33",
        "side=baseline step=qa status=ok duration_ms=20",
        "side=candidate step=candidate status=ok duration_ms=40",
        "quality=passed checks=passed human=pending",
        "verdict=observed_reduction",
    ] {
        assert!(result.contains(marker), "{marker} missing from {result}");
    }
    let original = fs::read(p.report()).unwrap();
    assert_eq!(result, invoke(&p, &"a".repeat(64), &"b".repeat(64), 0));
    assert_eq!(original, fs::read(p.report()).unwrap());
    assert!(!p.0.join("called").exists());
}

fn compare(p: &Project, exit: i32) -> String {
    invoke(p, &"a".repeat(64), &"b".repeat(64), exit)
}

#[test]
fn an_operator_decision_is_checked_against_the_current_attempt() {
    let p = Project::new();
    let a = Fixture::new("Rust", false);
    let b = Fixture::new("Rust", true);
    pair(&p, &a, &b);
    let dir = p.0.join(".factory").join(SECOND);
    let info = dir.metadata().unwrap();
    let proof = write(
        &p.0.join("binding"),
        &format!(
            "{} {} {SECOND} review decline\n{}",
            info.dev(),
            info.ino(),
            b.report
        ),
    );
    let path = dir.join("decision.txt");
    fs::write(&path, format!("{SECOND} review decline {proof}\n")).unwrap();
    let result = compare(&p, 0);
    assert!(result.contains("human=decline"));
    assert!(result.contains("verdict=regression"));
    fs::write(path, format!("{SECOND} review approve {proof}\n")).unwrap();
    assert!(compare(&p, 0).contains("verdict=inconclusive"));
}

#[test]
fn changed_work_duplicate_ids_unknown_environment_or_stale_evidence_block_comparison() {
    let p = Project::new();
    let a = Fixture::new("Rust", false);
    let b = Fixture::new("Rust", true);
    let key = "a".repeat(64);
    let other = "b".repeat(64);
    assert!(compare(&p, 1).contains("reason=baseline"));
    a.save(&p, &key);
    assert!(compare(&p, 1).contains("reason=candidate"));
    assert!(invoke(&p, &key, &key, 1).contains("duplicate"));
    assert!(invoke(&p, "../escape", &other, 1).contains("baseline"));
    let file = b.save(&p, &other);
    let text = fs::read_to_string(&file).unwrap();
    for field in ["context_sha256", "checks_sha256", "environment_sha256"] {
        let changed = text.replace(&format!("{field}={key}"), &format!("{field}={other}"));
        fs::write(&file, changed).unwrap();
        assert!(compare(&p, 1).contains("reason=incompatible"), "{field}");
    }
    for bad in [
        text.replace(&format!("environment_sha256={key}"), "environment_sha256=-"),
        text.replace("max_calls=4", "max_calls=1"),
        text.replacen("assignment=engineer", "assignment=", 1)
            .replacen("=\tdev", "=dev", 1),
        text.replace("assignment=engineer\tdev", "assignment=engineer\t.."),
        text.replace("state=complete", "state=failed"),
        text.replacen(
            &format!("assignment={BUILD}\t{key}"),
            &format!("assignment={BUILD}\t-"),
            1,
        ),
        text.replace("stage=run", "stage=unrecognised")
            .replace("\trun\t", "\tunrecognised\t"),
        text.replace("client_status=returned", "client_status=failed"),
        text.replace("state=complete\n", ""),
        text.replace("profile=Rust", "profile=Node"),
        text.replace("run\tfactory.", "trial\tfactory."),
        text.replace("dispatch=reviewer", "dispatch=qa"),
        text.replace("trace=v1", "trace=invalid"),
        text.replace("stage=run", "stage=run\nstage=run"),
        text.replace(
            &format!("selection_sha256={other}"),
            &format!("selection_sha256={key}"),
        ),
    ] {
        fs::write(&file, bad).unwrap();
        assert!(compare(&p, 1).contains("comparison=inconclusive"));
    }
    fs::write(&file, text).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(compare(&p, 1).contains("reason=candidate"));
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    let dir = p.0.join(".factory").join(SECOND);
    for name in [
        "report.txt",
        "stages-v1.tsv",
        &format!("usage-{SECOND}.tsv"),
    ] {
        let path = dir.join(name);
        let before = fs::read(&path).unwrap();
        fs::write(&path, "PRIVATE").unwrap();
        assert!(compare(&p, 1).contains("reason=candidate"));
        fs::write(&path, before).unwrap();
    }
    let link = p.0.join("other");
    fs::rename(&file, &link).unwrap();
    symlink(link, &file).unwrap();
    assert!(compare(&p, 1).contains("reason=candidate"));
    fs::remove_file(&file).unwrap();
    let mut stale = Fixture::new("Rust", true);
    let whole = stale.usage.clone();
    stale.usage = whole.replacen("\tUSD", "", 1);
    stale.save(&p, &other);
    assert!(compare(&p, 1).contains("reason=candidate"));
    stale.usage = whole;
    stale.usage.pop();
    stale.save(&p, &other);
    assert!(compare(&p, 1).contains("reason=candidate"));
    a.save(&p, &other);
    assert!(compare(&p, 1).contains("duplicate"));
    let linked = Project(p.0.join("linked"));
    symlink(&p.0, &linked.0).unwrap();
    assert!(compare(&linked, 1).contains("reason=baseline"));
}

#[test]
fn cheaper_quality_regressions_and_unresolved_controls_cannot_be_gains() {
    let p = Project::new();
    let a = Fixture::new("Rust", false);
    let mut b = Fixture::new("Rust", true);
    let original = b.report.clone();
    b.report = original
        .replace("quality_crap_max=2", "quality_crap_max=10")
        .replace("quality=passed", "quality=failed");
    let result = pair(&p, &a, &b);
    assert!(result.contains("cost_reduction_pct=33.33"));
    assert!(result.contains("verdict=regression"));
    b.report = b
        .report
        .replace("quality_functions=1", "quality_functions=2");
    let other_scope = pair(&p, &a, &b);
    assert!(other_scope.contains("measures=incomparable"));
    assert!(other_scope.contains("verdict=regression"));
    for report in [
        original.replace("quality=passed", "quality=unavailable"),
        original.replace("quality_test_sha256=", "quality_test_sha256=b"),
        original
            .replace("quality_duplicates=0", "quality_duplicates=1")
            .replace("quality=passed", "quality=review"),
        original.replace("quality=passed", ""),
    ] {
        b.report = report;
        b.save(&p, &"b".repeat(64));
        assert!(compare(&p, 0).contains("verdict=inconclusive"));
    }
    b.report = original.replace("base_passed=5\n", "");
    b.save(&p, &"b".repeat(64));
    assert!(compare(&p, 1).contains("reason=incompatible"));
    b.report = original
        .replace("base_passed=5", "base_passed=4")
        .replace("candidate_passed=5", "candidate_passed=4");
    b.save(&p, &"b".repeat(64));
    assert!(compare(&p, 1).contains("reason=incompatible"));
    for key in [
        "acceptance_sha256",
        "base_sha256",
        "revision",
        "goal_sha256",
        "file",
        "issue",
    ] {
        b.report = original.replace(&format!("\n{key}="), &format!("\n{key}=x"));
        b.save(&p, &"b".repeat(64));
        assert!(compare(&p, 1).contains("comparison=inconclusive"));
    }
}

fn failed(short: bool) -> Fixture {
    let mut x = Fixture::new("Node", short);
    x.selection = x
        .selection
        .split_once("client_status=")
        .unwrap()
        .0
        .to_string()
        + "client_status=timeout\nstop_stage=engineer\nstop_reason=timeout\nstate=failed\n";
    x.stages = x.stages.split_once("end\tok\t20").unwrap().0.to_string()
        + "end\tfailed\t40\nstop\ttimeout\n";
    x.usage = x.usage.lines().take(2).map(|s| format!("{s}\n")).collect();
    x.report = x
        .report
        .split_once("candidate_passed=")
        .unwrap()
        .0
        .to_string()
        + "stop_stage=engineer\nstop_reason=timeout\nstate=failed\n";
    x
}

#[test]
fn failed_calls_and_incomplete_currency_coverage_never_become_savings() {
    let p = Project::new();
    let a = failed(false);
    let b = failed(true);
    let result = pair(&p, &a, &b);
    assert_eq!(result.matches("calls=1 elapsed_ms=50").count(), 2);
    assert_eq!(result.matches("state=failed stop=timeout").count(), 2);
    assert!(result.contains("ceiling_reduction=1 call_reduction=0 time_reduction_ms=0"));
    assert!(result.contains("verdict=inconclusive"));
    let mut stopped = failed(true);
    stopped.selection = stopped
        .selection
        .split_once("dispatch=")
        .unwrap()
        .0
        .to_string()
        + "stop_stage=base\nstop_reason=checks_failed\nstate=failed\n";
    stopped.stages = stopped.stages.split_once("end\tok").unwrap().0.to_string()
        + "end\tfailed\t33\nstop\tchecks_failed\n";
    stopped.report = stopped
        .report
        .split_once("base_passed=")
        .unwrap()
        .0
        .to_string()
        + "stop_stage=base\nstop_reason=checks_failed\nstate=failed\n";
    stopped.usage = format!("{}\n", stopped.usage.lines().next().unwrap());
    assert!(
        pair(&p, &a, &stopped).contains("calls=0 elapsed_ms=33 state=failed stop=checks_failed")
    );
    let reversed = invoke(&p, &"b".repeat(64), &"a".repeat(64), 0);
    assert!(reversed.contains("comparison=matched"));
    assert!(reversed.contains("call_reduction=-1 time_reduction_ms=-17"));
    let mut a = Fixture::new("Node", false);
    let b = Fixture::new("Node", true);
    let original = a.usage.clone();
    for (usage, marker) in [
        (original.replacen("USD", "EUR", 1), "0.100001 EUR (1/3)"),
        (original.replace("USD", "US"), "cost=unavailable"),
        (original.replace("USD", "usd"), "cost=unavailable"),
        (original.replace("USD", "EUR"), "0.300003 EUR (3/3)"),
        (original.replace("0.100001", "0"), "0.00 USD (3/3)"),
        (
            original.replace("0.100001\tUSD", "-\t-"),
            "cost=unavailable",
        ),
        (original.replacen("0.100001", "-", 1), "0.200002 USD (2/3)"),
    ] {
        a.usage = usage;
        let result = pair(&p, &a, &b);
        assert!(result.contains(marker), "{result}");
        assert!(result.contains("cost_reduction_pct=unavailable"));
        assert!(result.contains("quality=unsupported"));
    }
    assert!(pair(&p, &a, &failed(true)).contains("verdict=regression"));
    let mut unavailable = b;
    unavailable.report = unavailable
        .report
        .replace("quality=unsupported", "quality=unknown");
    assert!(pair(&p, &a, &unavailable).contains("quality=unavailable"));
}

#[test]
fn a_satisfied_base_records_no_dispatch_and_no_percentage() {
    let p = Project::new();
    let satisfied = |short| {
        let mut x = Fixture::new("Node", short);
        x.selection =
            x.selection.split_once("dispatch=").unwrap().0.to_string() + "state=complete\n";
        x.stages = x.stages.split_once("begin\tworker").unwrap().0.to_string()
            + "skip\tworkers\nskip\tcandidate\n";
        x.usage = format!("{}\n", x.usage.lines().next().unwrap());
        x.report = x
            .report
            .split_once("base_satisfied=")
            .unwrap()
            .0
            .to_string()
            + "base_satisfied=true\nstate=already_satisfied\n";
        x
    };
    let result = pair(&p, &satisfied(false), &satisfied(true));
    assert_eq!(result.matches("calls=0 elapsed_ms=10").count(), 2);
    assert!(result.contains("call_reduction=0"));
    assert!(result.contains("cost_reduction_pct=unavailable"));
    assert!(result.contains("verdict=inconclusive"));
}

#[test]
fn incompatible_reports_and_invalid_arguments_do_not_reach_a_verdict() {
    let p = Project::new();
    for args in [
        vec!["--project", "."],
        vec!["--project", ".", "--candidate", "a", "--candidate", "b"],
        vec!["--project", ".", "--baseline", "a", "--baseline", "b"],
        vec!["--project", ".", "--candidate", "a", "--baseline", "b"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_factory"))
            .current_dir(&p.0)
            .arg("compare")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
    }
    let a = Fixture::new("Rust", false);
    let mut b = Fixture::new("Rust", true);
    let original = b.report.clone();
    a.save(&p, &"a".repeat(64));
    for report in [
        original.replace("reviewer=judge", "reviewer=PRIVATE"),
        original.replace(
            "dispatch=reviewer",
            "qa=x codex OpenAI\ndispatch=qa\nqa_decision=approved\ndispatch=reviewer",
        ),
        original.replace("engineer=dev codex OpenAI", "engineer=dev claude Anthropic"),
        original.replace(
            "state=review_required\n",
            "state=review_required\nPRIVATE\n",
        ),
        original.replace("state=review_required", "state=already_satisfied"),
        original.replace("state=review_required", "state=failed"),
    ] {
        b.report = report;
        b.save(&p, &"b".repeat(64));
        assert!(compare(&p, 1).contains("reason=candidate"));
    }
    for report in [
        original.replace("candidate_passed=5", "candidate_passed=4"),
        original.replace("review=approved", "review=unknown"),
        original.replace("candidate_sha256=", "candidate_sha256=b"),
        original.replace("patch_sha256=", "patch_sha256=b"),
    ] {
        b.report = report;
        let result = pair(&p, &a, &b);
        assert!(result.contains("checks=unverified"));
        assert!(result.contains("verdict=inconclusive"));
    }
}

#[test]
fn only_verified_models_and_observed_changes_are_reported() {
    let p = Project::new();
    let mut a = Fixture::new("Rust", true);
    a.selection = a.selection.replace(SECOND, ID);
    a.stages = a.stages.replace(SECOND, ID);
    a.usage = a.usage.replace(SECOND, ID);
    let mut b = Fixture::new("Rust", true);
    let same = pair(&p, &a, &b);
    assert!(!same.contains("changed="));
    assert!(same.contains("cost_reduction_pct=0.00"));
    assert!(same.contains("verdict=no_reduction"));
    let original = b.usage.clone();
    b.usage = original.replacen("0.100001", "0.100000", 1);
    let lower = pair(&p, &a, &b);
    assert!(lower.contains("cost=0.200001 USD"));
    assert!(lower.contains("verdict=observed_reduction"));
    b.usage = original.replacen("0.100001", "0.100002", 1);
    assert!(pair(&p, &a, &b).contains("verdict=no_reduction"));
    b.usage = original;
    let longer = Fixture::new("Rust", false);
    b.stages = b.stages.replace("end\tok\t40", "end\tok\t60");
    b.usage = b.usage.replace("0.100001\tUSD", "-\t-");
    let fewer = pair(&p, &longer, &b);
    assert!(fewer.contains("call_reduction=1 time_reduction_ms=0"));
    assert!(fewer.contains("verdict=observed_reduction"));
    b = Fixture::new("Rust", true);
    a.save(&p, &"a".repeat(64));
    let verified = "client_status=returned\nreported_model=claude-sonnet-4-6\nmodel_verification=verified\nstate=";
    b.selection = b
        .selection
        .replace(
            REVIEW,
            "reviewer\tjudge\tclaude\tAnthropic\tclaude-sonnet-4-6",
        )
        .replace("client_status=returned\nstate=", verified);
    b.stages = b.stages.replace("end\tok\t40", "end\tok\t39");
    b.usage = b
        .usage
        .replace("Anthropic\t-", "Anthropic\tclaude-sonnet-4-6")
        .replace("0.100001", "0.200002");
    let result = pair(&p, &a, &b);
    assert!(
        result.contains("changed=reviewer baseline=claude/- candidate=claude/claude-sonnet-4-6")
    );
    assert!(result.contains("call_reduction=0 time_reduction_ms=1"));
    assert!(result.contains("cost_reduction_pct=-100.00"));
    assert!(result.contains("verdict=observed_reduction"));
    let text = b.selection.clone();
    for invalid in [
        text.replace("reported_model=claude-sonnet-4-6", "reported_model=-"),
        text.replace("Anthropic\tclaude-sonnet-4-6", "Anthropic\tclaude-opus-4-6"),
        text.replace("verification=verified", "verification=unverified"),
        text.replace("state=complete", "result=refused\nstate=complete"),
        text.replace("Anthropic\tclaude-sonnet-4-6", "Anthropic\tPRIVATE"),
    ] {
        b.selection = invalid;
        b.save(&p, &"b".repeat(64));
        assert!(compare(&p, 1).contains("reason=candidate"));
    }
}

#[test]
fn blocked_workers_are_not_dispatches_and_stale_stop_evidence_is_rejected() {
    let p = Project::new();
    let a = failed(false);
    let mut b = failed(true);
    b.selection = b
        .selection
        .replace(
            &format!("dispatch={BUILD}\nclient_status=timeout"),
            "blocked=identity",
        )
        .replace("reason=timeout", "reason=approval_refused");
    b.stages = b.stages.replace("stop\ttimeout", "stop\tapproval_refused");
    b.usage = format!("{}\n", b.usage.lines().next().unwrap());
    b.report = b
        .report
        .replace("reason=timeout", "reason=approval_refused");
    a.save(&p, &"a".repeat(64));
    b.save(&p, &"b".repeat(64));
    assert!(compare(&p, 1).contains("reason=candidate"));
    b.report = b.report.replace("dispatch=engineer\n", "");
    let result = pair(&p, &a, &b);
    assert!(
        result
            .contains("ceiling=2 limit=4 calls=0 elapsed_ms=50 state=failed stop=approval_refused")
    );
    assert!(result.contains("cost_reduction_pct=unavailable"));
    b.report = b
        .report
        .replace("stop_stage=engineer", "stop_stage=reviewer");
    b.save(&p, &"b".repeat(64));
    assert!(compare(&p, 1).contains("reason=candidate"));
}

fn preparation(stage: &str, id: &str) -> Fixture {
    let hash = "a".repeat(64);
    let (plan, team, report) = if stage == "plan" {
        (
            id,
            vec![
                "product\tplanner\tcodex\tOpenAI\t-",
                "architect\tarchitect\tcodex\tOpenAI\t-",
            ],
            format!("profile=Rust\nbase_sha256={hash}\ncriterion=PRIVATE\nfile=src/code.rs\n"),
        )
    } else {
        (
            "factory.Example125",
            vec![QA],
            format!("plan_sha256={hash}\nacceptance_sha256={hash}\n"),
        )
    };
    let header = format!("v1\t{stage}\t{id}\t{plan}\n");
    let mut selection = format!(
        "format=1\nstage={stage}\nprofile=Rust\ncontext_sha256={hash}\nchecks_sha256={hash}\nenvironment_sha256={hash}\nmax_calls=2\n"
    );
    let mut stages = header.clone();
    let mut usage = header.clone();
    for worker in &team {
        selection += &format!("assignment={worker}\t{hash}\t{hash}\n");
    }
    selection += &format!("trace={header}");
    for worker in team {
        let role = worker.split_once('\t').unwrap().0;
        selection += &format!("dispatch={worker}\nclient_status=returned\n");
        stages += &format!("begin\tworker\t{role}\tcodex\nend\tok\t37\n");
        usage += &format!("worker\t{role}\tcodex\tOpenAI\t-\t-\t-\t-\t-\t-\t-\n");
    }
    selection += "state=complete\n";
    Fixture {
        selection,
        stages,
        usage,
        report,
    }
}

#[test]
fn planning_and_qa_are_distinct_stages_without_a_project_quality_verdict() {
    let p = Project::new();
    let a = preparation("plan", ID);
    let b = preparation("plan", SECOND);
    let result = pair(&p, &a, &b);
    assert!(result.contains("comparison=matched stage=plan profile=Rust"));
    assert_eq!(result.matches("calls=2 elapsed_ms=74").count(), 2);
    assert!(result.contains("verdict=inconclusive"));
    let mut b = preparation("qa", SECOND);
    b.save(&p, &"b".repeat(64));
    assert!(compare(&p, 1).contains("reason=incompatible"));
    b.report.clear();
    b.selection = b.selection.replace(
        "state=complete",
        "result=refused\nstop_stage=qa\nstop_reason=approval_refused\nstate=failed",
    );
    b.stages = b
        .stages
        .replace("end\tok\t37", "end\tfailed\t40\nstop\tapproval_refused");
    let result = pair(&p, &preparation("qa", ID), &b);
    assert!(result.contains("comparison=matched stage=qa profile=Rust"));
    assert!(result.contains("calls=1 elapsed_ms=40 state=failed stop=approval_refused"));
    assert!(result.contains("verdict=regression"));
}

#[test]
fn flag_measured_declines_only_for_matching_quality_scope() {
    let p = Project::new();
    let a = Fixture::new("Rust", false);
    let mut b = Fixture::new("Rust", true);
    let original = b.report.clone();
    for report in [
        original.replace("quality_crap_max=2", "quality_crap_max=3"),
        original.replace("quality_coverage=100", "quality_coverage=80"),
    ] {
        b.report = report;
        let result = pair(&p, &a, &b);
        assert!(result.contains("measures=regression"));
        assert!(result.contains("verdict=regression"));
    }
    let lower = original.replace("quality_coverage=100", "quality_coverage=80");
    for report in [
        lower.replace("quality_functions=1", "quality_functions=2"),
        lower.replace(
            &format!("candidate_sha256={}", "a".repeat(64)),
            &format!("candidate_sha256={}", "b".repeat(64)),
        ),
    ] {
        b.report = report;
        let result = pair(&p, &a, &b);
        assert!(result.contains("measures=incomparable"));
        assert!(result.contains("verdict=inconclusive"));
    }
}

#[test]
fn team_names_in_preparation_require_a_unique_verified_private_selection() {
    let p = Project::new();
    let mut a = preparation("plan", ID);
    a.save(&p, &"a".repeat(64));
    let project = write(
        &p.0.join("key"),
        p.0.canonicalize().unwrap().to_str().unwrap(),
    );
    let task = "d".repeat(64);
    let events = format!(
        "v1\t{project}\t{task}\tplan\t{ID}\t{ID}\n1\t123\tstart\t-\n2\t123\tbegin\tproduct\n3\t123\tend\tproduct\n4\t123\tbegin\tarchitect\n5\t123\tend\tarchitect\n"
    );
    write(
        &p.0.join(".factory")
            .join(ID)
            .join(format!("history-{ID}.tsv")),
        &events,
    );
    let render = || p.render(&["--lang", "en"], 0);
    assert!(render().contains("planner · codex"));
    a.selection = a.selection.replace("planner", "conflict");
    let path = a.save(&p, &"b".repeat(64));
    let page = render();
    assert!(!page.contains("planner · codex") && !page.contains("conflict · codex"));
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(render().contains("planner · codex"));
    fs::write(
        p.0.join(".factory").join(ID).join("plan.txt"),
        "replacement",
    )
    .unwrap();
    assert!(!render().contains("planner · codex"));
}

#[path = "efficiency/role_pairs.rs"]
mod role_pairs;
