use super::*;
use std::path::PathBuf;
use std::process::Stdio;

const PLAN: &str = "factory.PlanRun001";
const QA: &str = "factory.TestRun001";
const BASE: &str = "5f32befe80c4c4cace22e7b33238097365c2789537c22d5314b73ad66cd55e67";
const TEST: &str = "// <script>unexpected()</script>\nthrow Error('Do not execute');\n";

fn digest(text: &str) -> String {
    let mut child = std::process::Command::new("/usr/bin/shasum")
        .args(["-a", "256"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    String::from_utf8(result.stdout).unwrap()[..64].to_owned()
}

struct Prepared {
    p: Fixture,
    dir: PathBuf,
    header: String,
    sha: String,
}

impl Prepared {
    fn new() -> Self {
        let p = Fixture::new();
        let dir = p.0.join(".factory").join(PLAN);
        fs::create_dir(&dir).unwrap();
        let revision = p.git(&["rev-parse", "HEAD"]);
        let header = format!(
            "profile=Node\nissue=17\nrepository=demo/kit\nbranch=main\nrevision={revision}\ngoal_sha256={BASE}\nbase_sha256={BASE}\n"
        );
        let body = format!("{header}criterion=Compare 2 < 3 & reject <img>\nfile=src/a.mjs\n");
        fs::write(dir.join("plan.txt"), &body).unwrap();
        let sha = digest(&body);
        let item = Self {
            p,
            dir,
            header,
            sha,
        };
        item.trace("plan", PLAN, &item.sha, &["product", "architect"], 1);
        item
    }
    fn trace(&self, phase: &str, id: &str, hash: &str, roles: &[&str], mut seq: u64) {
        let project = digest(self.p.0.to_str().unwrap());
        let task = digest("demo/kit#17");
        let mut history = format!(
            "v1\t{project}\t{task}\t{phase}\t{id}\t{PLAN}\n{seq}\t1700000000000\tstart\t-\n"
        );
        let mut stages = format!("v1\t{phase}\t{id}\t{PLAN}\n");
        let mut usage = stages.clone();
        for r in roles {
            stages += &format!("begin\tworker\t{r}\tcodex\nend\tok\t15\n");
            usage += &format!("worker\t{r}\tcodex\tOpenAI\t-\t-\t-\t-\t-\t-\t-\n");
            for action in ["begin", "end"] {
                seq += 1;
                history += &format!("{seq}\t1700000000000\t{action}\t{r}\n");
            }
        }
        history += &format!("{}\t1700000000000\toutput\t{hash}\n", seq + 1);
        let name = if phase == "plan" {
            "stages-v1.tsv".to_string()
        } else {
            format!("qa-{id}.tsv")
        };
        for (file, text) in [
            (name, stages),
            (format!("usage-{id}.tsv"), usage),
            (format!("history-{id}.tsv"), history),
        ] {
            fs::write(self.dir.join(file), text).unwrap();
        }
    }
    fn test(&self) -> String {
        let manifest = format!(
            "plan_sha256={}\nacceptance_sha256={}\n",
            self.sha,
            digest(TEST)
        );
        fs::write(self.dir.join("acceptance.test.mjs"), TEST).unwrap();
        fs::write(self.dir.join("review.txt"), &manifest).unwrap();
        let hash = digest(&manifest);
        self.trace("qa", QA, &hash, &["qa"], 10);
        hash
    }
    fn selection(&self, review: Option<&str>) -> PathBuf {
        let (stage, id, key, trace, roles, fingerprint, output) = match review {
            Some(hash) => (
                "qa",
                QA,
                "d".repeat(64),
                format!("qa-{QA}.tsv"),
                &["qa"][..],
                format!("{}{}", self.header, self.sha),
                hash,
            ),
            None => (
                "plan",
                PLAN,
                "b".repeat(64),
                "stages-v1.tsv".into(),
                &["product", "architect"][..],
                self.header.clone(),
                self.sha.as_str(),
            ),
        };
        let revision = self.p.git(&["rev-parse", "HEAD"]);
        let context = digest(&format!(
            "{}\0{revision}\0{stage}\0Node\0{fingerprint}",
            self.p.0.display()
        ));
        let mut record = format!(
            "format=1\nselection_sha256={key}\nstage={stage}\nprofile=Node\ncontext_sha256={context}\nchecks_sha256={BASE}\nenvironment_sha256={BASE}\nmax_calls=3\n"
        );
        for role in roles {
            record += &format!("assignment={role}\t{role}-2\tcodex\tOpenAI\t-\t{BASE}\t{BASE}\n");
        }
        record += &format!("trace=v1\t{stage}\t{id}\t{PLAN}\n");
        for role in roles {
            record +=
                &format!("dispatch={role}\t{role}-2\tcodex\tOpenAI\t-\nclient_status=returned\n");
        }
        let hash = |name: &str| digest(&fs::read_to_string(self.dir.join(name)).unwrap());
        record += &format!(
            "stages_sha256={}\nusage_sha256={}\noutput_sha256={}\nstate=complete\n",
            hash(&trace),
            hash(&format!("usage-{id}.tsv")),
            output
        );
        let file = self
            .p
            .0
            .join(".factory")
            .join(format!("selection-{key}.tsv"));
        fs::write(&file, record).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        file
    }
}

fn payload(page: &str, id: &str, stage: &str, choice: &str) -> String {
    let pattern = format!(r#"data-review="{id} {stage} {choice} "#);
    let proof = page
        .split_once(&pattern)
        .expect("review action")
        .1
        .split_once('"')
        .unwrap()
        .0;
    assert_eq!(proof.len(), 64);
    format!("{id} {stage} {choice} {proof}")
}

#[test]
fn separate_plan_and_qa_reviews_leave_dispatch_approval_and_sources_untouched() {
    let f = Prepared::new();
    let selection = f.selection(None);
    let before = fs::read(&selection).unwrap();
    let public = String::from_utf8(f.p.offline("board --project . --lang en").stdout).unwrap();
    assert!(public.contains(r#"data-gate="scope""#));
    assert!(!public.contains("Compare 2") && !public.contains("src/a.mjs"));
    let live = Live::open(&f.p, "en");
    let page = live.page();
    for marker in [
        "Compare 2 &lt; 3 &amp; reject &lt;img&gt;",
        "src/a.mjs",
        "codex@OpenAI",
        "Call limit · 3",
        "<summary>Approve · Plan</summary>",
        &"b".repeat(64),
        &f.sha,
    ] {
        assert!(page.contains(marker), "{marker}");
    }
    assert!(page.contains("data-gate=\"scope\""));
    let approve = payload(&page, PLAN, "plan", "approve");
    assert_eq!(page, live.page());
    let saved = f.dir.join("decision-plan.txt");
    assert!(!saved.exists());
    assert!(live.confirm(&approve).starts_with("HTTP/1.1 204 "));
    assert!(live.confirm(&approve).starts_with("HTTP/1.1 409 "));
    let first = fs::read_to_string(&saved).unwrap();
    assert!(first.contains(&f.sha) && !first.contains("Compare"));
    assert_eq!(
        saved.metadata().unwrap().permissions().mode() & 0o777,
        0o600
    );
    let done = live.page();
    assert!(!done.contains("data-gate=\"scope\""));
    assert!(done.contains("Plan · Approved"));
    let invalid = approve.split_ascii_whitespace().next_back().unwrap();
    let command = format!("qa --project . --preset full --plan {PLAN} --approve {invalid}");
    assert_eq!(f.p.offline(&command).status.code(), Some(1));
    let review = f.test();
    let selected_test = f.selection(Some(&review));
    let before_test = fs::read(&selected_test).unwrap();
    let pending = live.page();
    for marker in [
        "data-gate=\"test\"",
        "Plan · Approved",
        "<summary>Request changes · QA</summary>",
        "&lt;script&gt;unexpected()&lt;/script&gt;",
        &f.sha,
        &review,
        &"d".repeat(64),
    ] {
        assert!(pending.contains(marker), "{marker}");
    }
    assert!(!pending.contains("<script>unexpected()"));
    assert!(live.confirm(&approve).starts_with("HTTP/1.1 409 "));
    let confirm = payload(&pending, QA, "qa", "changes");
    assert!(live.confirm(&confirm).starts_with("HTTP/1.1 204 "));
    assert!(
        live.confirm(&payload(&pending, QA, "qa", "approve"))
            .starts_with("HTTP/1.1 409 ")
    );
    let after = live.page();
    assert!(after.contains("QA · Changes requested") && !after.contains("data-gate=\"test\""));
    let invalid = confirm.split_ascii_whitespace().next_back().unwrap();
    let command = format!("run --project . --preset default --plan {PLAN} --approve {invalid}");
    assert_eq!(f.p.offline(&command).status.code(), Some(1));
    let second = fs::read_to_string(f.dir.join(format!("decision-qa-{QA}.txt"))).unwrap();
    assert!(second.contains(&review) && second.contains(&f.sha) && !second.contains("script"));
    assert_eq!(fs::read_to_string(saved).unwrap(), first);
    assert_eq!(fs::read(selection).unwrap(), before);
    assert_eq!(fs::read(selected_test).unwrap(), before_test);
    let snapshot = String::from_utf8(f.p.offline("board --project . --lang en").stdout).unwrap();
    assert!(
        snapshot.contains("QA · Changes requested") && !snapshot.contains("data-gate=\"test\"")
    );
    assert!(!snapshot.contains("Compare 2") && !snapshot.contains("unexpected()"));
    assert_eq!(
        fs::read_to_string(f.p.0.join("src/a.mjs")).unwrap(),
        "export const a = 1;\n"
    );
    assert_eq!(
        fs::read_to_string(f.dir.join("acceptance.test.mjs")).unwrap(),
        TEST
    );
    assert!(!f.p.0.join("unexpected").exists());
}

#[test]
fn modified_sources_test_or_plan_cannot_authorise_current_or_previous_gate() {
    let f = Prepared::new();
    let live = Live::open(&f.p, "pt");
    let page = live.page();
    assert!(live.confirm("invalid").starts_with("HTTP/1.1 409 "));
    let original = payload(&page, PLAN, "plan", "decline");
    let source = f.p.0.join("src/a.mjs");
    let content = fs::read(&source).unwrap();
    fs::write(&source, "changed").unwrap();
    assert!(live.confirm(&original).starts_with("HTTP/1.1 409 "));
    assert!(
        !live
            .page()
            .contains(&format!(r#"data-review="{PLAN} plan"#))
    );
    fs::write(&source, content).unwrap();
    f.test();
    assert!(live.confirm(&original).starts_with("HTTP/1.1 409 "));
    let test = payload(&live.page(), QA, "qa", "decline");
    for path in [
        source,
        f.dir.join("acceptance.test.mjs"),
        f.dir.join("plan.txt"),
        f.dir.join("review.txt"),
    ] {
        let content = fs::read(&path).unwrap();
        fs::write(&path, "changed").unwrap();
        assert!(live.confirm(&test).starts_with("HTTP/1.1 409 "));
        fs::write(&path, content).unwrap();
    }
    for bad in [
        test.replace(QA, PLAN),
        test.replace(" qa ", " plan "),
        test.replace("decline", "approve"),
    ] {
        assert!(live.confirm(&bad).starts_with("HTTP/1.1 409 "));
    }
    assert!(live.confirm(&test).starts_with("HTTP/1.1 204 "));
    assert!(live.page().contains("QA · Recusada"));
    assert!(!f.dir.join("decision-plan.txt").exists());
    assert!(!f.p.0.join("unexpected").exists());
}

#[test]
fn plan_review_rejects_copied_stale_or_ambiguous_selection_and_preserves_a_manual_path() {
    let f = Prepared::new();
    let file = f.selection(None);
    let live = Live::open(&f.p, "en");
    let page = live.page();
    let token = payload(&page, PLAN, "plan", "approve");
    let original = fs::read_to_string(&file).unwrap();
    let other = Prepared::new();
    let copy = other.selection(None);
    fs::write(copy, &original).unwrap();
    let second = Live::open(&other.p, "en");
    assert!(second.confirm(&token).starts_with("HTTP/1.1 409 "));
    assert!(
        !second
            .page()
            .contains(&format!(r#"data-review="{PLAN} plan"#))
    );
    for changed in [
        original.replace("max_calls=3", "max_calls=2"),
        original.replace("max_calls=3", "max_calls=1"),
        original.replace("context_sha256=", "context_sha256=0"),
    ] {
        fs::write(&file, changed).unwrap();
        assert!(live.confirm(&token).starts_with("HTTP/1.1 409 "));
    }
    fs::write(&file, original.replace("profile=Node", "profile=Rust")).unwrap();
    assert!(live.confirm(&token).starts_with("HTTP/1.1 409 "));
    assert!(live.page().contains("Invalid or stale evidence"));
    fs::write(&file, &original).unwrap();
    let alternate =
        f.p.0
            .join(".factory")
            .join(format!("selection-{}.tsv", "c".repeat(64)));
    fs::write(
        &alternate,
        original.replace(&"b".repeat(64), &"c".repeat(64)),
    )
    .unwrap();
    fs::set_permissions(&alternate, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(live.confirm(&token).starts_with("HTTP/1.1 409 "));
    fs::remove_file(alternate).unwrap();
    fs::remove_file(file).unwrap();
    assert!(live.confirm(&token).starts_with("HTTP/1.1 409 "));
    let page = live.page();
    assert!(page.contains("Selection and call limit unknown"));
    let manual = payload(&page, PLAN, "plan", "changes");
    assert!(live.confirm(&manual).starts_with("HTTP/1.1 204 "));
    assert!(live.page().contains("Plan · Changes requested"));
}

#[test]
fn recorded_plan_cannot_suppress_a_question_or_overwrite_a_damaged_receipt() {
    use std::os::unix::fs::MetadataExt;
    let f = Prepared::new();
    let live = Live::open(&f.p, "pt");
    let decline = payload(&live.page(), PLAN, "plan", "decline");
    assert!(live.confirm(&decline).starts_with("HTTP/1.1 204 "));
    assert!(live.page().contains("Plano · Recusada"));
    let root = f.p.0.metadata().unwrap();
    let file = f.p.0.join(".factory/questions.tsv");
    fs::write(
        &file,
        format!(
            "v1\t{}:{}\ndemo/kit\t17\t{PLAN}\t{}\t-\tConfirmar o limite\n",
            root.dev(),
            root.ino(),
            f.sha
        ),
    )
    .unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    let page = live.page();
    assert!(page.contains(r#"data-gate="question""#));
    assert!(!page.contains(&format!(r#"data-review="{PLAN} plan"#)));
    fs::remove_file(file).unwrap();
    let saved = f.dir.join("decision-plan.txt");
    fs::set_permissions(&saved, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(live.page().contains("Provas inválidas"));
    fs::set_permissions(&saved, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&saved, "corrupt").unwrap();
    assert!(live.confirm(&decline).starts_with("HTTP/1.1 409 "));
    assert!(live.page().contains("Provas inválidas"));
    assert_eq!(fs::read_to_string(saved).unwrap(), "corrupt");
}

#[test]
fn rust_qa_uses_the_matching_manifest_and_a_private_decision() {
    let mut f = Prepared::new();
    let mut bytes = Vec::new();
    for (name, data) in [
        ("Cargo.lock", ""),
        ("Cargo.toml", "[package]\n"),
        ("src/lib.rs", "pub fn total()->u8{2}\n"),
    ] {
        fs::write(f.p.0.join(name), data).unwrap();
        for field in [name, data] {
            bytes.extend(field.len().to_le_bytes());
            bytes.extend(field.as_bytes());
        }
    }
    let base = digest(&String::from_utf8(bytes).unwrap());
    f.header = f.header.replace("profile=Node", "profile=Rust").replace(
        &format!("base_sha256={BASE}"),
        &format!("base_sha256={base}"),
    );
    let body = format!("{}criterion=Return two\nfile=src/lib.rs\n", f.header);
    fs::write(f.dir.join("plan.txt"), &body).unwrap();
    f.sha = digest(&body);
    f.trace("plan", PLAN, &f.sha, &["product", "architect"], 1);
    f.test();
    fs::rename(
        f.dir.join("acceptance.test.mjs"),
        f.dir.join("acceptance.rs"),
    )
    .unwrap();
    let live = Live::open(&f.p, "en");
    let page = live.page();
    assert!(page.contains("src/lib.rs") && page.contains("Return two"));
    let approved = payload(&page, QA, "qa", "approve");
    assert!(live.confirm(&approved).starts_with("HTTP/1.1 204 "));
    assert!(live.page().contains("QA · Approved"));
    assert!(!f.p.0.join("unexpected").exists());
}
