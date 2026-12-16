use super::*;
use crate::bootstrap::team::evidence::valid_digest;
use history::History;
use project::sha256;

const UNAVAILABLE: &str = "Orientação indisponível";

pub(super) struct Review {
    pub root: PathBuf,
    pub plan: Revision,
    pub worker: String,
    pub model: &'static str,
    pub evidence: String,
}

impl Review {
    pub fn read(path: &Path, left: &Path, right: &Path) -> io::Result<Self> {
        let root = project_root(path)?;
        let plan = Revision::read(path)?;
        let result = compare::assess(&plan, left, right, false).map_err(Error::other)?;
        require(result.decision == "improved", UNAVAILABLE)?;
        result.track(path, &plan, false).map_err(Error::other)?;
        Self::new(
            root,
            plan,
            result.worker,
            result.model,
            &result.left,
            &result.right,
        )
    }

    fn new(
        root: PathBuf,
        plan: Revision,
        worker: String,
        model: &'static str,
        left: &str,
        right: &str,
    ) -> io::Result<Self> {
        let evidence = format!(
            "{}\t{}\t{}\t{}\t{}",
            sha256(plan.text.as_bytes())?,
            sha256(field(&plan.text, "current")?.as_bytes())?,
            sha256(field(&plan.text, "proposed")?.as_bytes())?,
            left,
            right
        );
        Ok(Self {
            root,
            plan,
            worker,
            model,
            evidence,
        })
    }

    pub fn preview(&self, history: &History) -> io::Result<String> {
        let [revision, current, proposed, left, right] = hashes(&self.evidence)?;
        Ok(format!(
            "guidance=optional\nstage=qa\nrole=qa\nproject_sha256={}\ntarget={}\nreserved={}\nreason=target_gain\norigin={}_declared\nworker_sha256={}\nmodel={}\nrevision_sha256={revision}\ncurrent={}\ncurrent_sha256={current}\nproposed={}\nguidance_sha256={proposed}\nleft_manifest_sha256={left}\nright_manifest_sha256={right}\nreplaces={}\nreview_sha256={}\n",
            self.plan.project,
            self.plan.target,
            self.plan.reserved,
            self.plan.origin,
            self.worker,
            self.model,
            field(&self.plan.text, "current")?,
            field(&self.plan.text, "proposed")?,
            history.current(),
            history.review(&self.evidence)?
        ))
    }

    fn decide(&self, action: &str, token: &str) -> io::Result<String> {
        let mut h = History::open(&self.root, self.plan.target, true)?;
        require(h.review(&self.evidence)? == token, UNAVAILABLE)?;
        h.append(action, &self.evidence)?;
        Ok(format!(
            "guidance={action}\napproval_sha256={}\n",
            h.current()
        ))
    }
}

pub(super) fn hashes(evidence: &str) -> io::Result<[&str; 5]> {
    require(evidence.split('\t').all(valid_digest), UNAVAILABLE)?;
    evidence
        .split('\t')
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| Error::other(UNAVAILABLE))
}

pub(super) fn withdraw(root: &Path, id: &str) -> io::Result<String> {
    require(valid_digest(id), UNAVAILABLE)?;
    for task in CASES.iter().filter(|c| c.role == "qa") {
        let mut h = History::open(root, task.id, false)?;
        if h.current() == id {
            h.append("withdraw", id)?;
            return Ok("guidance=withdrawn\n".into());
        }
    }
    Err(Error::other(UNAVAILABLE))
}

fn review(files: [&OsString; 3], action: Option<(&str, &str)>) -> io::Result<String> {
    let [plan, left, right] = files.map(Path::new);
    let r = Review::read(plan, left, right)?;
    match action {
        None => r.preview(&History::open(&r.root, r.plan.target, false)?),
        Some((choice, token)) => r.decide(choice, token),
    }
}

fn choice(args: &[OsString]) -> Option<(&str, &str)> {
    let [flag, token] = args else {
        return None;
    };
    let action = match flag.to_str()? {
        "--approve" => "approve",
        "--decline" => "decline",
        _ => return None,
    };
    Some((action, token.to_str()?))
}

pub(in crate::bootstrap) fn start(args: &[OsString]) -> ExitCode {
    let result = match args {
        [a, path, b, left, c, right, tail @ ..]
            if [a, b, c].map(|s| s.to_str().unwrap_or_default())
                == ["--plan", "--left", "--right"] =>
        {
            let action = choice(tail);
            if action.is_none() && !tail.is_empty() {
                return ExitCode::from(2);
            }
            review([path, left, right], action)
        }
        [a, root, b, id]
            if [a, b].map(|s| s.to_str().unwrap_or_default()) == ["--project", "--withdraw"] =>
        {
            withdraw(Path::new(root), id.to_str().unwrap_or_default())
        }
        _ => return ExitCode::from(2),
    };
    match result {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(_) => {
            println!("guidance=unavailable");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
pub(super) fn fixture(root: &Path, proposed: &str) -> Review {
    let local = root.join(".factory");
    fs::create_dir_all(&local).unwrap();
    let plan = Revision {
        text: format!("current=Check.\nproposed={proposed}\n"),
        project: sha256(root.canonicalize().unwrap().as_os_str().as_encoded_bytes()).unwrap(),
        origin: "simulated".into(),
        target: "qa-deadline",
        reserved: "qa-order",
    };
    Review::new(
        root.canonicalize().unwrap(),
        plan,
        "a".repeat(64),
        "claude-sonnet-4-6",
        &sha256(b"before").unwrap(),
        &sha256(b"after").unwrap(),
    )
    .unwrap()
}

#[cfg(test)]
impl Review {
    pub fn status(&self) -> String {
        self.preview(&History::open(&self.root, self.plan.target, false).unwrap())
            .unwrap()
    }

    pub fn decide_now(&self, action: &str) -> String {
        let preview = self.status();
        let reply = self
            .decide(action, field(&preview, "review_sha256").unwrap())
            .unwrap();
        field(&reply, "approval_sha256").unwrap().into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn exact_review_changes_on_decline_replacement_withdrawal_and_new_approval() {
        let root = Temp::new().unwrap();
        let a = fixture(&root.path, "Check boundaries.");
        let b = fixture(&root.path, "Check order.");
        let preview = a.status();
        for (key, value) in [
            ("current", "Check."),
            ("proposed", "Check boundaries."),
            ("target", "qa-deadline"),
            ("reserved", "qa-order"),
            ("reason", "target_gain"),
            ("origin", "simulated_declared"),
            ("replaces", "-"),
        ] {
            assert_eq!(field(&preview, key).unwrap(), value);
        }
        let stale = field(&preview, "review_sha256").unwrap();
        assert!(!a.root.join(".factory/guidance-qa-deadline.tsv").exists());
        assert!(withdraw(&a.root, &"a".repeat(64)).is_err());
        assert!(!a.root.join(".factory/guidance-qa-order.tsv").exists());
        let first = a.decide_now("approve");
        assert!(b.decide("approve", stale).is_err());
        assert_eq!(field(&b.status(), "replaces").unwrap(), first);
        let next = b.decide_now("approve");
        assert_ne!(first, next);
        assert!(withdraw(&a.root, &first).is_err());
        assert_eq!(a.decide_now("decline"), "-");
        assert!(withdraw(&a.root, &next).is_err());
        assert!(a.decide("approve", stale).is_err());
        let approved = a.decide_now("approve");
        assert_ne!(first, approved);
        assert_eq!(
            withdraw(&a.root, &approved).unwrap(),
            "guidance=withdrawn\n"
        );
        assert!(withdraw(&a.root, &approved).is_err());
        assert!(withdraw(&a.root, "-").is_err());
        assert_ne!(approved, a.decide_now("approve"));
        let log = fs::read_to_string(a.root.join(".factory/guidance-qa-deadline.tsv")).unwrap();
        assert_eq!(log.lines().count(), 6);
        assert!(!log.contains("Check"));
    }

    #[test]
    fn history_rejects_reordering_corruption_links_permissions_and_cross_project_reuse() {
        let root = Temp::new().unwrap();
        let r = fixture(&root.path, "Inspect.");
        let id = r.decide_now("approve");
        let p = r.root.join(".factory/guidance-qa-deadline.tsv");
        let text = fs::read_to_string(&p).unwrap();
        let other = fixture(&root.path.join("other"), "Inspect.");
        let clone = other.root.join(".factory/guidance-qa-deadline.tsv");
        fs::copy(&p, &clone).unwrap();
        assert!(withdraw(&other.root, &id).is_err());
        for corrupt in [
            text.replace("approve", "decline"),
            text.trim_end().into(),
            format!("{text}{text}"),
            "garbage\n".into(),
        ] {
            fs::write(&p, corrupt).unwrap();
            assert!(withdraw(&r.root, &id).is_err());
        }
        fs::write(&p, &text).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(withdraw(&r.root, &id).is_err());
        fs::rename(&p, p.with_extension("hidden")).unwrap();
        symlink(p.with_extension("hidden"), &p).unwrap();
        assert!(History::open(&r.root, r.plan.target, false).is_err());
        assert!(withdraw(&r.root, &id).is_err());
        assert!(hashes(&"a".repeat(64)).is_err());
        assert!(hashes("x\tx\tx\tx\tx").is_err());
    }
}
