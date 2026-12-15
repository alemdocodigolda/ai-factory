use super::super::{evidence::field, feedback};
use super::*;

mod approval;
mod history;
mod stage;
pub(in crate::bootstrap) use approval::start;
pub(in crate::bootstrap::team) use history::{Usage, usage};
pub(in crate::bootstrap::team) use stage::{Lease, select};

pub(in crate::bootstrap::team) struct Revision {
    pub(in crate::bootstrap::team) text: String,
    pub(in crate::bootstrap::team) project: String,
    pub origin: String,
    pub target: &'static str,
    pub reserved: &'static str,
}

pub(in crate::bootstrap::team) struct Version<'a> {
    revision: &'a Revision,
    pub header: String,
    note: String,
}

fn instructions(text: &str) -> io::Result<String> {
    let current = field(text, "current")?;
    let proposed = field(text, "proposed")?;
    require(current != proposed, "Orientações iguais")?;
    if !current.is_empty() {
        scope::project_guidance(current)?;
    }
    scope::project_guidance(proposed)?;
    let notes = format!("{current}\n{proposed}");
    let hidden = KEY
        .iter()
        .flat_map(|key| [key.sha256, key.steps, key.result, key.evidence]);
    for value in hidden {
        require(!notes.contains(value), "Conteúdo reservado")?;
    }
    Ok(notes)
}

fn origin(text: &str) -> io::Result<String> {
    require(
        text.ends_with('\n') && !text.contains('\r') && text.lines().count() == 6,
        "Plano inválido",
    )?;
    let source = field(text, "origin")?;
    require(matches!(source, "simulated" | "live"), "Origem inválida")?;
    require(
        field(text, "withheld_when_drafting")? == "true",
        "Reserva por confirmar",
    )?;
    Ok(source.into())
}

fn project_root(path: &Path) -> io::Result<PathBuf> {
    let local = path.parent().ok_or(Error::other("Projeto em falta"))?;
    require(
        local.ends_with(".factory") && local.symlink_metadata()?.is_dir(),
        "Diretório inválido",
    )?;
    let root = local.canonicalize()?;
    let root = root.parent().ok_or(Error::other("Projeto em falta"))?;
    Ok(root.to_owned())
}

fn cases(root: &Path, text: &str) -> io::Result<(&'static str, &'static str)> {
    let notes = instructions(text)?;
    let target = feedback::qualified(root, field(text, "target")?, &notes)?;
    let reserved = feedback::qualified(root, field(text, "reserved")?, &notes)?;
    require(target != reserved, "Casos repetidos")?;
    Ok((target, reserved))
}

impl Revision {
    pub fn read(path: &Path) -> io::Result<Self> {
        let root = project_root(path)?;
        let text = attempt::private(path)?;
        let origin = origin(&text)?;
        let (target, reserved) = cases(&root, &text)?;
        Ok(Self {
            text,
            origin,
            target,
            reserved,
            project: project::sha256(root.as_os_str().as_encoded_bytes())?,
        })
    }

    pub fn version(&self, side: &str) -> io::Result<Version<'_>> {
        require(matches!(side, "current" | "proposed"), "Versão inválida")?;
        let raw = field(&self.text, side)?;
        let note = if raw.is_empty() {
            String::new()
        } else {
            scope::project_guidance(raw)?
        };
        let header = format!(
            "guidance_version={side}\nguidance_sha256={}\nrevision_sha256={}\nproject_sha256={}\nguidance_origin={}\n",
            project::sha256(raw.as_bytes())?,
            project::sha256(self.text.as_bytes())?,
            self.project,
            self.origin
        );
        Ok(Version {
            revision: self,
            header,
            note,
        })
    }

    pub fn snapshot(&self, dir: &Path, existing: bool) -> io::Result<()> {
        let path = dir.join("guidance.tsv");
        if existing {
            return require(attempt::private(&path)? == self.text, "Plano alterado");
        }
        private(&path)?.write_all(self.text.as_bytes())
    }
}

impl Version<'_> {
    pub fn validate(&self, dir: &Path, report: &str) -> io::Result<()> {
        self.revision.snapshot(dir, true)?;
        let (preview, _) = report
            .split_once("approval_sha256=")
            .ok_or(Error::other("Aprovação ausente"))?;
        require(preview.contains(&self.header), "Plano incompatível")?;
        for (name, value) in self.header.lines().filter_map(|s| s.split_once('=')) {
            require(field(report, name)? == value, "Versão incompatível")?;
        }
        Ok(())
    }

    pub fn apply(&self, run: &mut Run<'_>, case: Input<'_>) -> io::Result<()> {
        require(
            [self.revision.target, self.revision.reserved].contains(&case.id),
            "Caso incompatível",
        )?;
        let qa = run
            .members
            .iter_mut()
            .find(|m| m.role.id == "qa")
            .ok_or(Error::other("Falta QA"))?;
        qa.guidance.clone_from(&self.note);
        run.evidence = Some(self.header.clone());
        Ok(())
    }
}

#[cfg(test)]
pub(in crate::bootstrap::team) fn simulated_uses(root: &Path, keys: &[&str]) {
    let fixture = approval::fixture(root, "Check edges.");
    let id = fixture.decide_now("approve");
    let mut log = history::History::open(root, fixture.plan.target, false).unwrap();
    for key in keys {
        let record = fs::read(root.join(".factory").join(format!("selection-{key}.tsv"))).unwrap();
        let digest = project::sha256(&record).unwrap();
        log.append("use", &format!("{id}\t{key}\t{digest}"))
            .unwrap();
    }
    log.append("withdraw", &id).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_snapshot_and_preapproval_header_must_refer_to_the_same_revision() {
        let temp = Temp::new().unwrap();
        let dir = &temp.path;
        assert!(project_root(&dir.join("plan")).is_err());
        let local = dir.join(".factory");
        fs::create_dir(&local).unwrap();
        assert_eq!(
            project_root(&local.join("plan")).unwrap(),
            dir.canonicalize().unwrap()
        );
        let plan = Revision {
            text: "current=\nproposed=Check.\n".into(),
            project: "project".into(),
            origin: "simulated".into(),
            target: "qa-deadline",
            reserved: "qa-order",
        };
        let version = plan.version("current").unwrap();
        assert!(version.note.is_empty());
        assert!(plan.version("unknown").is_err());
        plan.snapshot(dir, false).unwrap();
        let report = format!("{}approval_sha256=digest\n", version.header);
        assert!(version.validate(dir, &report).is_ok());
        assert!(
            version
                .validate(dir, &format!("approval_sha256=digest\n{}", version.header))
                .is_err()
        );
        assert!(
            version
                .validate(dir, &format!("{report}guidance_version=current\n"))
                .is_err()
        );
        fs::write(dir.join("guidance.tsv"), "modified").unwrap();
        assert!(version.validate(dir, &report).is_err());
    }

    #[test]
    fn both_revisions_must_be_distinct_private_bounded_notes() {
        let pair = |a: &str, b: &str| instructions(&format!("current={a}\nproposed={b}\n"));
        assert!(pair("", "Check the boundary").is_ok());
        assert!(pair("Check", "").is_err());
        assert!(pair("Check", "Check").is_err());
        assert!(pair("Check", &"a".repeat(300)).is_ok());
        let long = "a".repeat(301);
        for bad in [
            &long[..],
            " ",
            "\t",
            "bad\tnote",
            KEY[0].sha256,
            KEY[1].evidence,
            KEY[2].result,
            KEY[3].steps,
        ] {
            assert!(pair(bad, "Check").is_err());
            assert!(pair("Check", bad).is_err());
        }
    }

    #[test]
    fn require_one_origin_and_an_explicit_reservation() {
        let valid = "origin=live\nwithheld_when_drafting=true\ncurrent=\nproposed=x\ntarget=a\nreserved=b\n";
        assert_eq!(origin(valid).unwrap(), "live");
        assert_eq!(
            origin(&valid.replace("live", "simulated")).unwrap(),
            "simulated"
        );
        for bad in [
            valid.replace("true", "false"),
            valid.replace("live", "other"),
            valid.replace('\n', "\r\n"),
            valid.trim_end().into(),
            format!("{valid}extra\n"),
            valid.replace("target=a", "origin=live"),
        ] {
            assert!(origin(&bad).is_err());
        }
    }
}
