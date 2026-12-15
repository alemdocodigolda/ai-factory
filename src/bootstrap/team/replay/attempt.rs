use super::{CASES, Input, configuration, fixtures, project, require, verify};
use crate::bootstrap::team::evidence::{field, profile, validate_id};
use std::{
    io::{self, Error},
    os::unix::fs::MetadataExt,
    path::Path,
};

pub(in super::super) struct Attempt<'a> {
    pub case: Input<'a>,
    pub report: String,
    pub stages: String,
}

pub(in crate::bootstrap::team) fn private(path: &Path) -> io::Result<String> {
    let metadata = path.symlink_metadata()?;
    require(
        metadata.mode() & 0o077 == 0 && metadata.nlink() == 1 && metadata.len() <= 65536,
        "Registo inválido",
    )?;
    project::regular(path)
}

fn identity(report: &str, id: &str) -> io::Result<Input<'static>> {
    let name = field(report, "case")?;
    let case = *CASES
        .iter()
        .find(|c| c.id == name)
        .ok_or(Error::other("Caso desconhecido"))?;
    let config = configuration()?;
    let digest = verify(case, &config)?;
    header(report, id, case, &digest, &config)?;
    Ok(case)
}

pub(super) fn header(
    report: &str,
    id: &str,
    case: Input<'_>,
    digest: &str,
    config: &str,
) -> io::Result<()> {
    for (name, expected) in [
        ("format", "1"),
        ("attempt", id),
        ("case", case.id),
        ("version", &case.version.to_string()),
        ("role", case.role),
        ("profile", case.profile),
        ("configuration_sha256", config),
        ("case_sha256", digest),
    ] {
        require(field(report, name)? == expected, "Identidade incompatível")?;
    }
    Ok(())
}

fn inputs(report: &str, case: Input<'_>) -> io::Result<()> {
    let (_, test) = fixtures::simulator(case.id).ok_or(Error::other("Simulador em falta"))?;
    let base = fixtures::baseline(case, profile(report)?);
    require(
        field(report, "base_sha256")? == project::digest(&base)?,
        "Base alterada",
    )?;
    require(
        field(report, "acceptance_sha256")? == project::sha256(test.as_bytes())?,
        "Teste alterado",
    )?;
    require(
        matches!(field(report, "mode")?, "offline" | "trial"),
        "Modo inválido",
    )
}

fn files(id: &str) -> io::Result<(String, String)> {
    validate_id(id)?;
    let mut dir = std::path::PathBuf::new();
    for part in ["target", "replays", id] {
        dir.push(part);
        require(dir.symlink_metadata()?.is_dir(), "Diretório inválido")?;
    }
    require(
        dir.symlink_metadata()?.mode() & 0o077 == 0,
        "Tentativa não privada",
    )?;
    Ok((
        private(&dir.join("attempt.txt"))?,
        private(&dir.join("stages-v1.tsv"))?,
    ))
}

impl Attempt<'static> {
    pub fn read(id: &str) -> io::Result<Self> {
        Self::read_with(id, |report| {
            let case = identity(report, id)?;
            inputs(report, case)?;
            Ok(case)
        })
    }
}

impl<'a> Attempt<'a> {
    pub(super) fn read_with(
        id: &str,
        check: impl FnOnce(&str) -> io::Result<Input<'a>>,
    ) -> io::Result<Self> {
        let (report, stages) = files(id)?;
        let case = check(&report)?;
        require(
            stages.starts_with(&format!("v1\trun\t{id}\t-\n"))
                && field(&report, "stages_sha256")? == project::sha256(stages.as_bytes())?,
            "Etapas incompatíveis",
        )?;
        Ok(Self {
            case,
            report,
            stages,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bootstrap::process::Temp;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[test]
    fn private_reports_are_bounded_to_64_kib() {
        let temp = Temp::new().unwrap();
        let path = temp.path.join("attempt.txt");
        fs::write(&path, "a".repeat(65536)).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(private(&path).unwrap().len(), 65536);
        fs::write(&path, "a".repeat(65537)).unwrap();
        assert!(private(&path).is_err());
    }
}
