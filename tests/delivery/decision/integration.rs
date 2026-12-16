#[path = "defects.rs"]
mod defects;
use super::*;
use std::os::unix::fs::MetadataExt;
use std::time::{SystemTime, UNIX_EPOCH};

const AGAIN: &str = "factory.Example124";

impl Fixture {
    fn integration_row(&self, id: &str, pr: &str, commit: &str) -> String {
        let path = self.0.join(".factory").join(id).join("report.txt");
        let hash = super::super::checked(
            self.command("/usr/bin/shasum")
                .args(["-a", "256"])
                .arg(path),
        );
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis();
        format!(
            "merged\t{id}\t{}\tteam/tool\tmain\t{pr}\t{commit}\t{ms}\n",
            &hash[..64]
        )
    }

    fn integrations(&self, rows: &str) {
        let dir = self.0.metadata().unwrap();
        let path = self.0.join(".factory/integrations.tsv");
        fs::write(&path, format!("v1\t{}:{}\n{rows}", dir.dev(), dir.ino())).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }

    fn change(&self, value: u8) -> String {
        fs::write(
            self.0.join("src/a.mjs"),
            format!("export const a = {value};\n"),
        )
        .unwrap();
        self.git(&["commit", "-qm", "reviewed", "--", "src/a.mjs"]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn view_integrations(&self, lang: &str) -> String {
        let out = self
            .command(env!("CARGO_BIN_EXE_factory"))
            .env("PATH", self.0.join("sentinels"))
            .args(["board", "--project", ".", "--lang", lang])
            .output()
            .unwrap();
        assert!(out.status.success());
        assert!(!self.0.join("unexpected").exists());
        let html = String::from_utf8(out.stdout).unwrap();
        assert!(!html.contains("PRIVATE_MARKER"));
        html
    }

    fn github_origin(&self) {
        self.git(&[
            "remote",
            "set-url",
            "origin",
            "https://github.com/team/tool.git",
        ]);
    }
}

#[test]
fn confirmed_integration_is_dated_once_and_preserves_the_original_pr_link() {
    let p = Fixture::new();
    p.approve();
    assert!(p.deliver("FAIL_PR", "no").status.success());
    p.github_origin();
    assert!(!p.view_integrations("en").contains("class=\"integrated\""));
    let commit = p.change(2);
    let row = p.integration_row(RUN, "11", &commit);
    let ms = row.trim_end().split('\t').next_back().unwrap();
    p.integrations(&row);
    p.integrations(&format!("{row}{row}"));
    let refs = p.git(&["show-ref"]);
    let index = fs::read(p.0.join(".git/index")).unwrap();
    for (lang, label) in [("pt", "Integrado"), ("en", "Integrated")] {
        let page = p.view_integrations(lang);
        assert!(page.contains(label));
        assert_eq!(page.matches("class=\"integrated\"").count(), 1);
        assert!(page.contains(&format!("data-utc=\"{ms}\"")));
        assert!(page.contains(&commit) && page.contains(LINK));
        assert!(!page.contains("Merge unconfirmed") && !page.contains("Integração por confirmar"));
        assert_eq!(page, p.view_integrations(lang));
    }
    assert_eq!(refs, p.git(&["show-ref"]));
    assert_eq!(index, fs::read(p.0.join(".git/index")).unwrap());
    for bad in [
        row.replace("merged", "open"),
        row.replace("merged", "closed"),
        row.replace("merged", "superseded"),
        row.replace("team/tool", "team/other"),
        row.replace("\tmain\t", "\tunsafe\t"),
        row.replace("\t11\t", "\t22\t"),
        row.replace(ms, ""),
        row.replace(ms, "1"),
        row.replace(ms, "253402300799999"),
        row.replace(RUN, AGAIN),
        row.replace(&commit, "HEAD"),
        row.replace(&commit, &"z".repeat(40)),
        format!("{row}{}", row.replace(RUN, AGAIN)),
        row.replace(row.split('\t').nth(2).unwrap(), &"f".repeat(64)),
        format!("{row}{}", row.replace("merged", "superseded")),
    ] {
        p.integrations(&bad);
        let page = p.view_integrations("en");
        assert!(page.contains(LINK) && page.contains("Merge unconfirmed"));
        assert!(!page.contains("class=\"integrated\""));
    }
    p.integrations(&row);
    p.git(&[
        "remote",
        "set-url",
        "origin",
        "https://github.com/team/other",
    ]);
    assert!(!p.view_integrations("en").contains("class=\"integrated\""));
}

#[test]
fn integration_needs_exact_change_in_target_history_not_just_a_push_or_similar_commit() {
    let p = Fixture::new();
    p.approve();
    assert!(!p.deliver("FAIL_PR", "yes").status.success());
    p.github_origin();
    assert!(p.view_integrations("en").contains("Push confirmed"));
    p.git(&["switch", "-qc", "other"]);
    let side = p.change(2);
    p.git(&["switch", "-q", "main"]);
    p.git(&["commit", "-q", "--allow-empty", "-m", "unrelated"]);
    let unrelated = p.git(&["rev-parse", "HEAD"]);
    fs::write(p.0.join("other.txt"), "extra").unwrap();
    p.git(&["add", "other.txt"]);
    fs::write(p.0.join("src/a.mjs"), "export const a = 2;\n").unwrap();
    p.git(&["commit", "-qam", "ambiguous"]);
    let ambiguous = p.git(&["rev-parse", "HEAD"]);
    let different = p.change(3);
    let wrong_base = p.change(2);
    for commit in [side, unrelated, ambiguous, different, wrong_base] {
        p.integrations(&p.integration_row(RUN, "-", &commit));
        let page = p.view_integrations("en");
        assert!(page.contains("Push confirmed"));
        assert!(!page.contains("class=\"integrated\""));
    }
}

fn second_integration(p: &Fixture, first: &str) -> String {
    let second = p.change(1);
    let dir = p.0.join(".factory");
    let other = dir.join(AGAIN);
    fs::create_dir(&other).unwrap();
    for file in ["change.patch", "report.txt"] {
        let src = fs::read_to_string(dir.join(RUN).join(file)).unwrap();
        fs::write(other.join(file), src.replace(first, &second)).unwrap();
    }
    for copy in ["base", "candidate"] {
        for name in ["src/a.mjs", "tests/a.test.mjs", "package.json"] {
            let path = other.join(copy).join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::copy(dir.join(RUN).join(copy).join(name), path).unwrap();
        }
    }
    let html = String::from_utf8(
        p.offline(&format!("board --project . --run {AGAIN}"))
            .stdout,
    )
    .unwrap();
    let cmd = request(&html.replace(AGAIN, RUN), "approve").replace(RUN, AGAIN);
    assert!(p.offline(&cmd).status.success());
    p.change(2)
}

#[test]
fn two_integrations_of_one_task_keep_distinct_attempts_and_withdrawals() {
    let p = Fixture::new();
    p.approve();
    p.github_origin();
    let first = p.git(&["rev-parse", "HEAD"]);
    p.git(&["commit", "-q", "--allow-empty", "-m", "new parent"]);
    let one = p.change(2);
    let row = p.integration_row(RUN, "-", &one);
    let stamp = p.0.join(".factory").join(RUN).join("decision-time.tsv");
    let undated = stamp.with_extension("legacy");
    fs::rename(&stamp, &undated).unwrap();
    let time = row.trim_end().split('\t').next_back().unwrap();
    p.integrations(&row.replace(time, "0"));
    assert!(!p.view_integrations("en").contains("class=\"integrated\""));
    p.integrations(&row);
    assert!(p.view_integrations("en").contains("class=\"integrated\""));
    fs::rename(undated, stamp).unwrap();
    let two = second_integration(&p, &first);
    let next = p.integration_row(AGAIN, "-", &two);
    p.integrations(&format!("{row}{next}"));
    let page = p.view_integrations("en");
    assert_eq!(page.matches("class=\"integrated\"").count(), 2);
    assert!(page.contains(&one) && page.contains(&two));
    p.integrations(&format!("{}{next}", row.replace("merged", "superseded")));
    let page = p.view_integrations("en");
    assert_eq!(page.matches("class=\"integrated\"").count(), 1);
    assert!(page.contains(&two) && !page.contains(&one));
}

#[test]
fn the_exact_change_without_a_local_approval_is_not_a_confirmed_integration() {
    let p = Fixture::new();
    p.github_origin();
    let sha = p.change(2);
    p.integrations(&p.integration_row(RUN, "-", &sha));
    assert!(!p.view_integrations("en").contains("class=\"integrated\""));
}
