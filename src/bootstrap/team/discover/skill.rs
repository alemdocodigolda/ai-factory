//! An explicit, local text format. No YAML loader, home search or recursive includes.
use super::super::{
    evidence::{bounded, open_regular, require, valid_digest},
    project,
    stages::clock::project_id,
};
use crate::bootstrap::skills;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::File,
    io::{self, Error, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    process::ExitCode,
    time::{SystemTime, UNIX_EPOCH},
};

const LIMIT: usize = 16 * 1024;
const INVALID: &str = "invalid_skill";
const REFERENCE: &str = "unsupported_reference";
const FIELD: &str = "unsupported_field";
const STALE: &str = "invalid_approval";

pub fn start(args: &[OsString]) -> ExitCode {
    let [action, flag, root, value, rest @ ..] = args else {
        return ExitCode::from(2);
    };
    if flag != "--project" {
        return ExitCode::from(2);
    }
    let root = Path::new(root);
    let value = value.to_str().unwrap_or_default();
    let result = match (action.to_str(), rest) {
        (Some("preferences"), _) => super::super::preferences::review(root, &args[3..]),
        (Some("inspect"), []) => inspect(root, value, None),
        (Some("inspect"), [flag, key]) if flag == "--approve" => inspect(root, value, Some(key)),
        (Some("withdraw"), []) => withdraw(root, value),
        _ => return ExitCode::from(2),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Skill recusada. {err}");
            ExitCode::FAILURE
        }
    }
}

fn slug(name: &str) -> bool {
    name.len() <= 64
        && name.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

fn directory(path: &Path) -> io::Result<()> {
    require(
        path.components().as_path().symlink_metadata()?.is_dir(),
        INVALID,
    )
}

fn read(path: &Path, remaining: usize) -> io::Result<String> {
    let file = open_regular(path, File::options().read(true))?;
    require(file.metadata()?.mode() & 0o111 == 0, INVALID)?;
    let data = bounded(&file, remaining as u64)?;
    require(!data.chars().any(|c| c.is_control() && c != '\n'), INVALID)?;
    Ok(data)
}

fn plain(text: &str) -> io::Result<()> {
    require(!text.trim().is_empty(), REFERENCE)?;
    let text = text.to_ascii_lowercase();
    for marker in ["](", "://", "reference:", "include:"] {
        require(!text.contains(marker), REFERENCE)?;
    }
    Ok(())
}

fn reference(dir: &Path, path: &str, remaining: usize) -> io::Result<String> {
    let name = path
        .strip_prefix("references/")
        .and_then(|s| s.strip_suffix(".md"));
    require(name.is_some_and(slug), REFERENCE)?;
    directory(&dir.join("references"))?;
    let text = read(&dir.join(path), remaining)?;
    plain(&text)?;
    Ok(text)
}

struct Document {
    description: String,
    path: String,
    text: String,
    review: String,
}

fn fields(meta: &str) -> io::Result<BTreeMap<&str, &str>> {
    let mut fields = BTreeMap::new();
    for line in meta.lines() {
        let (key, value) = line.split_once(": ").ok_or(Error::other(FIELD))?;
        require(matches!(key, "name" | "description" | "reference"), FIELD)?;
        require(!value.trim().is_empty(), FIELD)?;
        let error = if key == "reference" { REFERENCE } else { FIELD };
        require(fields.insert(key, value).is_none(), error)?;
    }
    Ok(fields)
}

fn parse<'a>(source: &'a str, name: &str) -> io::Result<(&'a str, Option<&'a str>, &'a str)> {
    let (meta, body) = source
        .strip_prefix("---\n")
        .and_then(|s| s.split_once("\n---\n"))
        .ok_or(Error::other(FIELD))?;
    let fields = fields(meta)?;
    require(fields.get("name") == Some(&name), INVALID)?;
    let description = fields.get("description").ok_or(Error::other(FIELD))?;
    plain(body)?;
    Ok((description, fields.get("reference").copied(), body))
}

fn hash(text: &str) -> io::Result<String> {
    skills::sha256(text).map_err(Error::other)
}

fn source_dir(root: &Path, name: &str) -> io::Result<std::path::PathBuf> {
    require(slug(name) && !skills::reserved(name), INVALID)?;
    let mut dir = root.to_path_buf();
    directory(root)?;
    for part in [".agents", "skills", name] {
        dir.push(part);
        directory(&dir)?;
    }
    Ok(dir)
}

fn document(root: &Path, name: &str) -> io::Result<Document> {
    let dir = source_dir(root, name)?;
    let source = read(&dir.join("SKILL.md"), LIMIT)?;
    let (description, path, body) = parse(&source, name)?;
    let mut text = body.to_owned();
    if let Some(path) = path {
        let note =
            reference(&dir, path, LIMIT - source.len()).map_err(|_| Error::other(REFERENCE))?;
        text.push_str(&format!("\nref={path}\n{note}"));
    }
    let review = hash(&format!(
        "project-skill-v1\0{}\0{source}\0{text}",
        project_id(root)?
    ))?;
    Ok(Document {
        description: description.into(),
        path: path.unwrap_or("none").into(),
        text,
        review,
    })
}

fn inspect(root: &Path, name: &str, approval: Option<&OsString>) -> io::Result<()> {
    let doc = document(root, name)?;
    if let Some(token) = approval {
        require(token == doc.review.as_str(), STALE)?;
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(Error::other)?
            .as_nanos();
        let data = format!("{name}\t{}\t{time}\n", doc.review);
        let id = hash(&data)?;
        let path = project::factory_dir(root)?.join(format!("skill-{id}.txt"));
        File::options()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(path)?
            .write_all(data.as_bytes())?;
        println!("approval_sha256={id}");
    } else {
        println!(
            "source=.agents/skills/{name}/SKILL.md\nname={name}\ndescription={:?}\nreference={}\ncapabilities=text\ninstructions={:?}\nsha256={}\nreview_sha256={}",
            doc.description,
            doc.path,
            doc.text,
            hash(&doc.text)?,
            doc.review
        );
    }
    Ok(())
}

fn open_receipt(root: &Path, id: &str, withdraw: bool) -> io::Result<File> {
    require(valid_digest(id), STALE)?;
    directory(root)?;
    let dir = root.join(".factory");
    directory(&dir)?;
    let file = open_regular(
        &dir.join(format!("skill-{id}.txt")),
        File::options().read(true).append(withdraw),
    )?;
    require(file.metadata()?.mode() & 0o077 == 0, STALE)?;
    file.try_lock().map_err(Error::other)?;
    Ok(file)
}

fn receipt(root: &Path, id: &str, withdraw: bool) -> io::Result<(File, String)> {
    let file = open_receipt(root, id, withdraw)?;
    let data = bounded(&file, 256)?;
    require(hash(&data)? == id, STALE)?;
    Ok((file, data))
}

fn withdraw(root: &Path, id: &str) -> io::Result<()> {
    // An appended withdrawal invalidates this receipt permanently, even after reapproval.
    let (mut file, _) = receipt(root, id, true)?;
    writeln!(file, "withdrawn")?;
    println!("skill=withdrawn");
    Ok(())
}

pub(in crate::bootstrap::team) fn approved(
    root: &Path,
    id: &str,
) -> io::Result<(String, String, String)> {
    let (_lock, data) = receipt(root, id, false)?;
    let [name, review, _] = data
        .split('\t')
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| Error::other(STALE))?;
    let doc = document(root, name)?;
    require(doc.review == review, STALE)?;
    let digest = hash(&doc.text)?;
    Ok((format!("project/{name}"), doc.text, digest))
}
