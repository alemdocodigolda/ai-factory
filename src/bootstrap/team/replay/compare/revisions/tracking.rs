use super::*;
use crate::bootstrap::team::{
    evidence::{bounded, open_regular, require},
    replay::private,
};
use std::{
    fs::{self, File},
    io::Write,
    os::unix::fs::MetadataExt,
};

// Two private manifests (64 KiB each), a separator and a digest line.
// Recheck the underlying attempts on every use. A receipt alone proves nothing.
fn load(path: &Path) -> io::Result<Option<String>> {
    let file = match open_regular(path, File::options().read(true)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    require(file.metadata()?.mode() & 0o077 == 0, "Referência pública")?;
    bounded(&file, 2 * 65536 + 66).map(Some)
}

fn baseline(plan: &guidance::Revision, text: &str) -> Result<Assessment> {
    let (proof, data) = text.split_once('\n').ok_or("invalid_baseline")?;
    if project::sha256(data.as_bytes()).map_err(|_| "invalid_baseline")? != proof {
        return Err("invalid_baseline");
    }
    let (left, right) = data.split_once("\n\n").ok_or("invalid_baseline")?;
    evaluate(plan, &format!("{left}\n"), right, false).map_err(|_| "stale_baseline")
}

fn save(path: &Path, data: &str) -> io::Result<()> {
    let proof = project::sha256(data.as_bytes())?;
    // Publish only complete data. Another writer must never replace the first gain.
    let staging = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = private(&staging)?;
    let result = write!(file, "{proof}\n{data}")
        .and_then(|_| file.sync_data())
        .and_then(|_| fs::hard_link(&staging, path));
    fs::remove_file(staging)?;
    result
}

impl Assessment {
    pub(in crate::bootstrap::team::replay) fn track(
        &self,
        path: &Path,
        plan: &guidance::Revision,
        record: bool,
    ) -> Result<&'static str> {
        let revision = project::sha256(plan.text.as_bytes()).map_err(|_| "revision")?;
        let path = path.with_file_name(format!("improvement-{revision}.tsv"));
        if let Some(data) = load(&path).map_err(|_| "invalid_baseline")? {
            return self.against(&baseline(plan, &data)?);
        }
        if !record {
            return Ok("untracked");
        }
        if self.decision != "improved" {
            return Err("unproven_gain");
        }
        save(&path, &self.manifests).map_err(|_| "record_failed")?;
        Ok("recorded")
    }

    pub(super) fn against(&self, prior: &Self) -> Result<&'static str> {
        if prior.decision != "improved"
            || (self.model, &self.worker) != (prior.model, &prior.worker)
        {
            return Err("incompatible_baseline");
        }
        let pairs = matched(&prior.proposed, &self.proposed)?;
        if self.decision == "blocked"
            || pairs
                .iter()
                .any(|(_, a, b)| metrics::change(a, b) == "regression")
        {
            return Err("regression");
        }
        if self.decision != "improved" {
            return Err("unproven_gain");
        }
        if self.manifests == prior.manifests {
            return Ok("unchanged");
        }
        self.fresh_since(prior)?;
        Ok("retained")
    }

    fn fresh_since(&self, prior: &Self) -> Result<()> {
        let seen: BTreeSet<_> = prior.proposed.values().map(|t| &t.id).collect();
        if self.proposed.values().any(|t| seen.contains(&t.id)) {
            return Err("reused_attempt");
        }
        let mut latest = 0;
        for trial in prior.proposed.values() {
            latest = latest.max(trial.started.ok_or("invalid_date")?);
        }
        for trial in self.proposed.values() {
            if trial.started.ok_or("invalid_date")? <= latest {
                return Err("invalid_date");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bootstrap::process::Temp;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn only_a_single_private_bounded_copy_can_be_read_and_never_replaced() {
        let dir = Temp::new().unwrap();
        let path = dir.path.join("tracked.tsv");
        assert!(load(&path).unwrap().is_none());
        let limit = 131138;
        let payload = "x".repeat(limit - 65);
        save(&path, &payload).unwrap();
        let text = load(&path).unwrap().unwrap();
        assert_eq!(text.len(), limit);
        assert!(text.ends_with(&payload));
        assert!(save(&path, "other").is_err());
        assert_eq!(fs::read_dir(&dir.path).unwrap().count(), 1);
        assert_eq!(load(&path).unwrap().unwrap(), text);
        let link = dir.path.join("link");
        symlink(&path, &link).unwrap();
        assert!(load(&link).is_err());
        assert!(save(&link, "other").is_err());
        assert_eq!(load(&path).unwrap().unwrap(), text);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        assert!(load(&path).is_err());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        fs::write(&path, format!("{text}x")).unwrap();
        assert!(load(&path).is_err());
        fs::write(&path, text).unwrap();
        fs::hard_link(&path, dir.path.join("alias")).unwrap();
        assert!(load(&path).is_err());
    }

    #[test]
    fn a_valid_checksum_alone_cannot_substitute_for_trial_evidence() {
        let plan = guidance::Revision {
            text: "current=Check.\nproposed=Check more.\n".into(),
            project: "project".into(),
            origin: "live".into(),
            target: "qa-deadline",
            reserved: "qa-order",
        };
        let raw = "before\n\nafter\n";
        let digest = project::sha256(raw.as_bytes()).unwrap();
        let signed = format!("{digest}\n{raw}");
        assert_eq!(baseline(&plan, &signed).err(), Some("stale_baseline"));
        for bad in [
            "missing".into(),
            format!("{signed}x"),
            format!("{digest}\n"),
        ] {
            assert_eq!(baseline(&plan, &bad).err(), Some("invalid_baseline"));
        }
    }
}
