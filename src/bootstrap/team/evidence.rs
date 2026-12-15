use super::Profile;
use std::{
    io::{self, Error},
    path::Path,
};

pub(super) fn require(condition: bool, message: &'static str) -> io::Result<()> {
    condition.then_some(()).ok_or(Error::other(message))
}

pub(super) fn field<'a>(report: &'a str, name: &str) -> io::Result<&'a str> {
    let prefix = format!("{name}=");
    let mut values = report.lines().filter_map(|line| line.strip_prefix(&prefix));
    let value = values.next().ok_or(Error::other("Relatório incompleto"))?;
    require(values.next().is_none(), "Campo repetido no relatório")?;
    Ok(value)
}

pub(super) fn valid_digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(super) fn digest<'a>(report: &'a str, name: &str) -> io::Result<&'a str> {
    let hash = field(report, name)?;
    require(valid_digest(hash), "Identificador SHA-256 inválido")?;
    Ok(hash)
}

pub(super) fn profile(report: &str) -> io::Result<Profile> {
    match field(report, "profile")? {
        "Rust" => Ok(Profile::Rust),
        "Node" => Ok(Profile::Node),
        _ => Err(Error::other("Perfil desconhecido")),
    }
}

pub(super) fn validate_id(id: &str) -> io::Result<()> {
    let suffix = id
        .strip_prefix("factory.")
        .ok_or(Error::other("Execução inválida"))?;
    require(
        suffix.len() == 10 && suffix.bytes().all(|b| b.is_ascii_alphanumeric()),
        "Execução inválida",
    )
}

pub(super) fn run_dir(root: &Path, id: &str) -> io::Result<std::path::PathBuf> {
    validate_id(id)?;
    let parent = root.join(".factory");
    let dir = parent.join(id);
    for path in [&parent, &dir] {
        require(
            path.symlink_metadata()?.is_dir(),
            "Diretório de execução inválido",
        )?;
    }
    Ok(dir)
}
