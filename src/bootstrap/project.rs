use super::process::Temp;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Error, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
pub type Files = BTreeMap<PathBuf, String>;

pub(super) fn regular(path: &Path) -> io::Result<String> {
    if !path.symlink_metadata()?.is_file() {
        return Err(Error::other("Ficheiro não regular"));
    }
    fs::read_to_string(path)
}

fn directory(path: &Path) -> io::Result<()> {
    if !path.symlink_metadata()?.is_dir() {
        return Err(Error::other("Diretório inválido"));
    }
    Ok(())
}

fn sources(root: &Path, rel: &Path, files: &mut Files, ext: &str) -> io::Result<()> {
    directory(&root.join(rel))?;
    for entry in fs::read_dir(root.join(rel))? {
        let entry = entry?;
        let key = rel.join(entry.file_name());
        if entry.path().is_dir() {
            sources(root, &key, files, ext)?;
        } else if key.extension() == Some(std::ffi::OsStr::new(ext)) {
            files.insert(key, regular(&entry.path())?);
        }
    }
    Ok(())
}

pub(super) fn collect(root: &Path, ext: &str, manifests: &[&str]) -> io::Result<Files> {
    directory(root)?;
    let mut files = Files::new();
    for &file in manifests {
        files.insert(file.into(), regular(&root.join(file))?);
    }
    for dir in ["src", "tests"] {
        sources(root, Path::new(dir), &mut files, ext)?;
    }
    Ok(files)
}

pub fn snapshot(root: &Path) -> io::Result<Files> {
    let files = collect(root, "rs", &["Cargo.toml", "Cargo.lock", "README.md"])?;
    if files[Path::new("Cargo.toml")] != include_str!("../../Cargo.toml") {
        return Err(Error::other("Perfil Rust incompatível"));
    }
    if !files.contains_key(Path::new("src/main.rs")) {
        return Err(Error::other("Entrada da CLI em falta"));
    }
    Ok(files)
}

pub fn save(dir: &Path, files: &Files) -> io::Result<()> {
    fs::create_dir(dir)?;
    for (name, data) in files {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::File::create_new(path)?.write_all(data.as_bytes())?;
    }
    Ok(())
}

pub fn digest(files: &Files) -> io::Result<String> {
    let mut buffer = Vec::new();
    for (name, data) in files {
        let path = name.as_os_str().as_encoded_bytes();
        buffer.extend(path.len().to_le_bytes());
        buffer.extend(path);
        buffer.extend(data.len().to_le_bytes());
        buffer.extend(data.as_bytes());
    }
    sha256(&buffer)
}

pub fn sha256(bytes: &[u8]) -> io::Result<String> {
    let mut cmd = Command::new("/usr/bin/shasum")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .args(["-a", "256"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    cmd.stdin.take().unwrap().write_all(bytes)?;
    let result = cmd.wait_with_output()?;
    if !result.status.success() {
        return Err(Error::other("Falha no cálculo SHA-256"));
    }
    Ok(String::from_utf8_lossy(&result.stdout)[..64].to_owned())
}

pub(super) fn factory_dir(root: &Path) -> io::Result<PathBuf> {
    let parent = root.join(".factory");
    if !parent.exists() {
        fs::create_dir(&parent)?
    }
    directory(&parent)?;
    Ok(parent)
}

pub fn create_run(root: &Path) -> io::Result<PathBuf> {
    let parent = factory_dir(root)?;
    let id = Temp::new()?;
    let dir = parent.join(id.path.file_name().unwrap());
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(&dir)?;
    dir.canonicalize()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuses_linked_source_or_output() {
        let tmp = Temp::new().unwrap();
        let link = tmp.path.join(".factory");
        std::os::unix::fs::symlink(&tmp.path, &link).unwrap();
        assert!(create_run(&tmp.path).is_err());
        assert!(sources(&tmp.path, Path::new(".factory"), &mut Files::new(), "rs").is_err());
        assert!(regular(&link).is_err());
    }
    #[test]
    fn preserves_local_changes_and_detects_drift() {
        let tmp = Temp::new().unwrap();
        let root = tmp.path.join("input");
        let files = super::super::tests::fixture(&root);
        let dir = tmp.path.join("copy");
        save(&dir, &files).unwrap();
        assert_eq!(snapshot(&dir).unwrap(), files);
        fs::write(dir.join("src/main.rs"), "changed").unwrap();
        assert_ne!(
            digest(&files).unwrap(),
            digest(&snapshot(&dir).unwrap()).unwrap()
        );
        assert_eq!(snapshot(&root).unwrap(), files);
    }
}
