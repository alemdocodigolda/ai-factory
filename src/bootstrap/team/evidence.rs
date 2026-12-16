use super::Profile;
use std::{
    fs::{File, OpenOptions},
    io::{self, Error, Read},
    os::unix::fs::MetadataExt,
    path::Path,
    time::SystemTime,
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

pub(super) fn valid_digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(super) fn open_regular(path: &Path, options: &OpenOptions) -> io::Result<File> {
    let info = path.symlink_metadata()?;
    require(info.is_file() && info.nlink() == 1, "Ficheiro inválido")?;
    let file = options.open(path)?;
    let opened = file.metadata()?;
    require(
        (opened.dev(), opened.ino()) == (info.dev(), info.ino()),
        "O ficheiro mudou",
    )?;
    Ok(file)
}

pub(super) fn bounded(file: &File, limit: u64) -> io::Result<String> {
    let mut text = String::new();
    file.take(limit + 1).read_to_string(&mut text)?;
    require(text.len() as u64 <= limit, "Ficheiro demasiado grande")?;
    Ok(text)
}

pub(super) fn read_report(root: &Path, id: &str) -> io::Result<(String, SystemTime)> {
    read_local(root, id, "report.txt")
}

pub(super) fn read_local(root: &Path, id: &str, name: &str) -> io::Result<(String, SystemTime)> {
    let path = run_dir(root, id)?.join(name);
    let file = open_regular(&path, File::options().read(true))?;
    let modified = file.metadata()?.modified()?;
    Ok((bounded(&file, 65536)?, modified))
}

pub(super) fn private_record(path: &Path) -> io::Result<String> {
    let file = open_regular(path, File::options().read(true))?;
    require(file.metadata()?.mode() & 0o077 == 0, "Invalid permissions")?;
    let text = bounded(&file, 65536)?;
    text.ends_with('\n')
        .then_some(text)
        .ok_or(Error::other("Incomplete record"))
}

pub(super) fn selection_record(root: &Path, key: &str) -> io::Result<String> {
    require(valid_digest(key), "Invalid selection")?;
    let dir = root.join(".factory");
    for folder in [root, &dir] {
        require(folder.symlink_metadata()?.is_dir(), "Invalid selection")?;
    }
    private_record(&dir.join(format!("selection-{key}.tsv")))
}
