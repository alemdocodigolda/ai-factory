use super::super::{
    board,
    evidence::{bounded, field, open_regular, require, run_dir},
    local_task, project,
};
use std::{
    fs::File,
    io::{self, Error, ErrorKind, Seek, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub(in crate::bootstrap::team) fn project_id(root: &Path) -> io::Result<String> {
    project::sha256(root.canonicalize()?.as_os_str().as_encoded_bytes())
}

pub(in crate::bootstrap::team) fn task_id(key: &str) -> io::Result<String> {
    project::sha256(key.as_bytes())
}

fn history_task(phase: &str, evidence: &str, attempt: &str) -> io::Result<String> {
    if matches!(phase, "plan" | "qa")
        && evidence.lines().any(|line| line.starts_with("local_task="))
    {
        let task = field(evidence, "local_task")?;
        require(
            task.strip_prefix("local:")
                .is_some_and(local_task::valid_id),
            "Origem do plano inválida",
        )?;
        require(
            !evidence
                .lines()
                .any(|line| line.starts_with("issue=") || line.starts_with("repository=")),
            "Origem do plano ambígua",
        )?;
        return task_id(task);
    }
    task_id(&board::task_key(evidence, attempt).0)
}

fn previous(file: &File) -> io::Result<u64> {
    require(
        file.metadata()?.permissions().mode() & 0o777 == 0o600,
        "Sequência pública",
    )?;
    let text = bounded(file, 20)?;
    let value = text.parse::<u64>().map_err(Error::other)?;
    require(
        value > 0 && text == format!("{value:020}"),
        "Sequência inválida",
    )?;
    Ok(value)
}

fn locked_counter(path: &Path) -> io::Result<(File, u64)> {
    let (counter, new) = match File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
    {
        Ok(file) => (file, true),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => (
            open_regular(path, File::options().read(true).write(true))?,
            false,
        ),
        Err(e) => return Err(e),
    };
    counter.try_lock()?;
    let current = if new { 0 } else { previous(&counter)? };
    Ok((counter, current))
}

fn next(path: &Path) -> io::Result<u64> {
    let (mut counter, current) = locked_counter(path)?;
    let n = current
        .checked_add(1)
        .ok_or(Error::other("Sequência esgotada"))?;
    // Keep the locked inode and overwrite a fixed width without truncation.
    counter.rewind()?;
    counter.write_all(format!("{n:020}").as_bytes())?;
    counter.unlock()?;
    Ok(n)
}

pub(super) struct Clock {
    factory: PathBuf,
    file: File,
}

impl Clock {
    pub(super) fn new(root: &Path, header: &str, evidence: &str) -> io::Result<Self> {
        let fields = header.split('\t').collect::<Vec<_>>();
        let ["v1", phase, attempt, plan] = fields.as_slice() else {
            return Err(Error::other("Cabeçalho inválido"));
        };
        let project = project_id(root)?;
        let task = history_task(phase, evidence, attempt)?;
        let dir = run_dir(root, if *phase == "qa" { plan } else { attempt })?;
        let mut file = File::options()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(dir.join(format!("history-{attempt}.tsv")))?;
        writeln!(file, "v1\t{project}\t{task}\t{phase}\t{attempt}\t{plan}")?;
        let mut clock = Self {
            factory: root.join(".factory"),
            file,
        };
        clock.append("start", "-", SystemTime::now())?;
        Ok(clock)
    }

    fn append(&mut self, kind: &str, label: &str, at: SystemTime) -> io::Result<()> {
        let ms = at
            .duration_since(UNIX_EPOCH)
            .map_err(Error::other)?
            .as_millis();
        require(
            self.factory.symlink_metadata()?.is_dir(),
            "Diretório inválido",
        )?;
        let seq = next(&self.factory.join("history-sequence-v1"))?;
        writeln!(self.file, "{seq}\t{ms}\t{kind}\t{label}")
    }
}

// A partial timeline must remain a prefix and never influence the workflow.
pub(super) fn record(clock: &mut Option<Clock>, kind: &str, label: &str) {
    if let Some(active) = clock
        && active.append(kind, label, SystemTime::now()).is_err()
    {
        *clock = None;
    }
}

#[cfg(test)]
mod tests;
