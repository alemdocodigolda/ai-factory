use super::super::checked;
use super::{Fixture, RUN, request};
use std::{fs, os::unix::fs::PermissionsExt, path::Path};

const TASK: &str = ".factory/tasks/81.txt";
const TEXT: &str = "title=PRIVATE_MARKER\ngoal=PRIVATE_MARKER\nCA-01=PRIVATE_MARKER\n";

fn value<'a>(text: &'a str, key: &str) -> &'a str {
    text.lines().find_map(|s| s.strip_prefix(key)).unwrap()
}

impl Fixture {
    fn sha(&self, path: &Path) -> String {
        checked(
            self.command("/usr/bin/shasum")
                .args(["-a", "256"])
                .arg(path),
        )[..64]
            .into()
    }

    fn local() -> Self {
        let p = Self::new();
        for name in ["gh", "codex", "claude", "curl", "node", "cargo"] {
            p.stub(name, ": > unexpected; exit 1");
        }
        p.stub(
            "git",
            r#"case "$1" in
    rev-parse|config|ls-files|status) exec /usr/bin/git "$@" ;;
    *) echo "$*" >> unexpected; exit 1 ;;
esac"#,
        );
        let task = p.0.join(TASK);
        fs::create_dir(task.parent().unwrap()).unwrap();
        fs::write(&task, TEXT).unwrap();
        fs::set_permissions(task, fs::Permissions::from_mode(0o600)).unwrap();
        let proof = checked(p.command(env!("CARGO_BIN_EXE_factory")).args([
            "task",
            "check",
            "--project",
            ".",
            "--profile",
            "node",
            "--local-task",
            "81",
        ]));
        let dir = p.0.join(".factory").join(RUN);
        let path = dir.join("report.txt");
        let text = fs::read_to_string(&path).unwrap();
        let evidence = proof
            .lines()
            .filter(|s| !s.starts_with("profile=") && !s.starts_with("base_sha256="))
            .map(|s| format!("{}\n", s.replace("review_sha256=", "task_review_sha256=")))
            .collect::<String>();
        fs::write(
            &path,
            format!(
                "profile=Node\n{evidence}file={}",
                text.split_once("\nfile=").unwrap().1
            ),
        )
        .unwrap();
        p.receipt();
        p
    }

    fn receipt(&self) {
        let dir = self.0.join(".factory").join(RUN);
        let key = "a".repeat(64);
        let trace = format!("v1\trun\t{RUN}\t-\n");
        let save = |name: &str, text: &str| {
            let path = dir.join(name);
            fs::write(&path, text).unwrap();
            self.sha(&path)
        };
        let stages = save(
            "stages-v1.tsv",
            &format!(
                "{trace}begin\tbase\t-\t-\nend\tok\t1\nbegin\tworker\tengineer\tcodex\nend\tok\t1\nbegin\tcandidate\t-\t-\nend\tok\t1\nbegin\tworker\treviewer\tclaude\nend\tok\t1\n"
            ),
        );
        let usage = save(
            &format!("usage-{RUN}.tsv"),
            &format!(
                "{trace}worker\tengineer\tcodex\tOpenAI\t-\t-\t-\t-\t-\t-\t-\nworker\treviewer\tclaude\tAnthropic\t-\t-\t-\t-\t-\t-\t-\n"
            ),
        );
        let build = "engineer\tengineer-01\tcodex\tOpenAI\t-";
        let review = "reviewer\treviewer-01\tclaude\tAnthropic\t-";
        let output = self.sha(&dir.join("report.txt"));
        let path = dir.with_file_name(format!("selection-{key}.tsv"));
        fs::write(&path,format!("format=1\nselection_sha256={key}\nstage=run\nprofile=Node\ncontext_sha256={key}\nchecks_sha256={key}\nenvironment_sha256={key}\nmax_calls=2\nassignment={build}\t{key}\t{key}\nassignment={review}\t{key}\t{key}\ntrace={trace}dispatch={build}\nclient_status=returned\ndispatch={review}\nclient_status=returned\nstages_sha256={stages}\nusage_sha256={usage}\noutput_sha256={output}\nstate=complete\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }

    fn decide(&self, cmd: &str, code: i32) {
        let out = self
            .command(env!("CARGO_BIN_EXE_factory"))
            .args(cmd.split_ascii_whitespace())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code), "{out:?}");
        assert!(!self.0.join("unexpected").exists());
        for bytes in [&out.stdout, &out.stderr] {
            assert!(!String::from_utf8_lossy(bytes).contains("PRIVATE_MARKER"));
        }
    }
}

#[test]
fn each_local_choice_needs_its_own_confirmation_and_remains_private() {
    for (choice, pt, en) in [
        ("approve", "Aprovada", "Approved"),
        ("decline", "Recusada", "Declined"),
        ("changes", "Alterações pedidas", "Changes requested"),
    ] {
        let p = Fixture::local();
        let dir = p.0.join(".factory").join(RUN);
        let refs = p.git(&["show-ref"]);
        let index = fs::read(p.0.join(".git/index")).unwrap();
        let report = fs::read_to_string(dir.join("report.txt")).unwrap();
        let decision = dir.join("decision.txt");
        let mut cmd = String::new();
        for (lang, worker, effect) in [
            ("pt", "Recomendação do revisor", "não cria uma branch"),
            ("en", "Reviewer recommendation", "does not create a branch"),
        ] {
            let html = p.panel(lang);
            let task = value(&report, "task_sha256=");
            assert!(html.contains(&format!("Local · 81 · {}", &task[..12])));
            assert!(html.contains(worker) && html.contains(effect));
            assert!(!html.contains(task) && !html.contains("href="));
            for key in ["revision=", "candidate_sha256=", "patch_sha256="] {
                assert!(html.contains(value(&report, key)));
            }
            assert!(html.contains(RUN) && !html.contains("#81"));
            let command = request(&html, choice);
            if !cmd.is_empty() {
                assert_eq!(cmd, command);
            }
            cmd = command;
        }
        assert!(!decision.exists());
        p.decide(&cmd, 0);
        let record = fs::read_to_string(&decision).unwrap();
        assert_eq!(
            record,
            format!(
                "{RUN} review {choice} {}\n",
                cmd.split_whitespace().last().unwrap()
            )
        );
        assert_eq!(
            fs::metadata(&decision).unwrap().permissions().mode() & 0o777,
            0o600
        );
        p.decide(&cmd, 1);
        assert_eq!(fs::read_to_string(decision).unwrap(), record);
        for (lang, human, label) in [("pt", "Decisão humana", pt), ("en", "Human decision", en)] {
            let html = p.panel(lang);
            assert!(html.contains(&format!("{human} · {label}")));
            assert!(!html.contains("factory decide"));
        }
        assert!(!p.deliver("FAIL_PR", "no").status.success());
        assert_eq!(fs::read_to_string(dir.join("report.txt")).unwrap(), report);
        assert_eq!(fs::read_to_string(p.0.join(TASK)).unwrap(), TEXT);
        assert_eq!(fs::read(p.0.join(".git/index")).unwrap(), index);
        assert_eq!(p.git(&["show-ref"]), refs);
        assert_eq!(
            p.git(&["status", "--porcelain", "--untracked-files=no"]),
            ""
        );
    }
}

#[test]
fn stale_or_altered_local_proposals_cannot_record_a_decision() {
    let p = Fixture::local();
    let dir = p.0.join(".factory").join(RUN);
    let approve = request(&p.panel("en"), "approve");
    p.decide(&approve.replace("approve", "decline"), 1);
    let report = dir.join("report.txt");
    let original = fs::read_to_string(&report).unwrap();
    let changed_case = original.replace(value(&original, "acceptance_sha256="), &"d".repeat(64));
    fs::write(&report, changed_case).unwrap();
    p.decide(&approve, 1);
    // Refreshing a card cannot turn a changed test digest into reviewed evidence.
    let refreshed = p.panel("pt");
    if refreshed.contains("factory decide") {
        p.decide(&request(&refreshed, "approve"), 1);
    }
    fs::write(&report, &original).unwrap();
    for file in [
        p.0.join(TASK),
        dir.join("change.patch"),
        dir.join("candidate/src/a.mjs"),
        dir.join("base/src/a.mjs"),
        dir.join("stages-v1.tsv"),
        dir.with_file_name(format!("selection-{}.tsv", "a".repeat(64))),
    ] {
        let before = fs::read_to_string(&file).unwrap();
        fs::write(&file, format!("{} ", before.trim_end())).unwrap();
        p.decide(&approve, 1);
        fs::write(&file, before).unwrap();
    }
    let old = p.0.join("old");
    fs::rename(&dir, &old).unwrap();
    fs::create_dir(&dir).unwrap();
    for entry in fs::read_dir(old).unwrap() {
        let entry = entry.unwrap();
        fs::rename(entry.path(), dir.join(entry.file_name())).unwrap();
    }
    p.decide(&approve, 1);
    p.git(&["commit", "--allow-empty", "-qm", "next"]);
    p.decide(&request(&p.panel("en"), "approve"), 1);
    assert!(!dir.join("decision.txt").exists());
}

#[test]
fn copied_projects_mixed_origins_and_ambiguous_receipts_cannot_grant_approval() {
    let p = Fixture::local();
    let dir = p.0.join(".factory").join(RUN);
    let approve = request(&p.panel("en"), "approve");
    let report = dir.join("report.txt");
    let original = fs::read_to_string(&report).unwrap();
    let other = Fixture::local();
    let copy = other.0.join(".factory").join(RUN);
    fs::copy(&report, copy.join("report.txt")).unwrap();
    assert!(!other.panel("en").contains("factory decide"));
    other.decide(&approve, 1);
    assert!(!copy.join("decision.txt").exists());
    for key in [
        "task=legacy",
        "issue=81",
        "branch=main",
        "repository=team/tool",
    ] {
        fs::write(&report, format!("{key}\n{original}")).unwrap();
        assert!(!p.panel("en").contains("factory decide"));
        p.decide(&approve, 1);
    }
    fs::write(&report, original).unwrap();
    let receipt = dir.with_file_name(format!("selection-{}.tsv", "a".repeat(64)));
    let approved = fs::read_to_string(&receipt).unwrap();
    fs::write(&receipt, approved.replace("profile=Node", "profile=Rust")).unwrap();
    p.decide(&approve, 1);
    fs::write(&receipt, approved).unwrap();
    let duplicate = dir.with_file_name(format!("selection-{}.tsv", "b".repeat(64)));
    fs::copy(receipt, duplicate).unwrap();
    p.decide(&approve, 1);
    assert!(!dir.join("decision.txt").exists());
}

#[path = "local/delivery.rs"]
mod delivery;
