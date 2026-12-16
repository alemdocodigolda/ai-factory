use super::{decision::proof, history::timestamp};
use crate::bootstrap::{
    team::{
        evidence::{field, read_local, require, run_dir},
        github,
        stages::clock,
    },
    utc_ms,
};
use std::{
    fs::File,
    io::{self, Error, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

pub(super) const FILE: &str = "delivery.tsv";

pub(super) enum Delivery {
    Pushed,
    Draft { url: String, number: i32, ms: u64 },
}

fn header(root: &Path, id: &str, report: &str) -> io::Result<String> {
    let project = clock::project_id(root)?;
    let token = proof(root, id, &format!("push {project}"), report)?;
    Ok(format!("v1\tpush\t{token}\n"))
}

fn line(push: &str, number: i32, ms: u64) -> io::Result<String> {
    let row = format!("draft\t{number}\t{ms}");
    let token = super::super::project::sha256(format!("{push}{row}").as_bytes())?;
    Ok(format!("{row}\t{token}\n"))
}

fn prefix(report: &str) -> Option<String> {
    let repo = github::slug(field(report, "repository").ok()?)?;
    Some(format!("https://github.com/{repo}/pull/"))
}

fn draft(push: &str, text: &str, report: &str) -> Option<Delivery> {
    let mut fields = text.split('\t').skip(1);
    let number = github::number(fields.next()?)?;
    let ms = timestamp(fields.next()?)?;
    if text != line(push, number, ms).ok()? {
        return None;
    }
    let url = format!("{}{number}", prefix(report)?);
    Some(Delivery::Draft { url, number, ms })
}

pub(super) fn read(root: &Path, id: &str, report: &str) -> Option<Delivery> {
    let (text, _) = read_local(root, id, FILE).ok()?;
    let push = header(root, id, report).ok()?;
    let rest = text.strip_prefix(&push)?;
    Some(draft(&push, rest, report).unwrap_or(Delivery::Pushed))
}

// Keep the first confirmed event even if the second write is interrupted.
pub(in super::super) fn pushed(root: &Path, id: &str, report: &str) -> io::Result<File> {
    let push = header(root, id, report)?;
    let mut file = File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(run_dir(root, id)?.join(FILE))?;
    file.write_all(push.as_bytes())?;
    file.sync_data()?;
    Ok(file)
}

pub(in super::super) fn created(
    root: &Path,
    id: &str,
    report: &str,
    mut file: File,
    url: &str,
) -> io::Result<()> {
    let number = prefix(report)
        .and_then(|base| github::number(url.strip_prefix(&base)?))
        .ok_or(Error::other("Resposta inválida"))?;
    let ms = utc_ms().ok_or(Error::other("Data indisponível"))?;
    let row = line(&header(root, id, report)?, number, ms)?;
    file.write_all(row.as_bytes())?;
    file.sync_data()?;
    require(
        matches!(read(root, id, report), Some(Delivery::Draft { url: saved, .. }) if saved == url),
        "Recibo indisponível",
    )
}
