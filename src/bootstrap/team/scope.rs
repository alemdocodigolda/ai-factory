mod create;
mod edits;

use super::super::{
    AGENTS, Adapter, Files,
    roles::{ROLES, Role},
};
use std::{
    io::{self, Error},
    path::Path,
};

pub use create::create;
pub use edits::edits;

pub struct Member {
    pub role: &'static Role,
    pub name: String,
    pub adapter: &'static Adapter,
    pub guidance: String,
    pub(super) permit: Option<super::replay::trial::Permit>,
}

fn guidance(row: &str) -> io::Result<(&str, String)> {
    let Some((binding, note)) = row.split_once(" | ") else {
        return Ok((row, String::new()));
    };
    Ok((binding, project_guidance(note)?))
}

const PREFIX: &str = "Project guidance: ";

impl Member {
    pub(super) fn note(&self) -> &str {
        self.guidance
            .strip_prefix(PREFIX)
            .and_then(|s| s.strip_suffix('\n'))
            .unwrap_or("")
    }
}

pub(super) fn project_guidance(note: &str) -> io::Result<String> {
    if note.trim().is_empty() || note.len() > 300 || note.chars().any(char::is_control) {
        return Err(Error::other("Orientação de projeto inválida"));
    }
    Ok(format!("{PREFIX}{note}\n"))
}

fn member(row: &str, role: &'static Role) -> io::Result<Member> {
    let (binding, guidance) = guidance(row)?;
    let parts: Vec<_> = binding.split_ascii_whitespace().collect();
    let [_, name, id] = parts.as_slice() else {
        return Err(Error::other("Membro inválido"));
    };
    if !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
        return Err(Error::other("Nome inválido"));
    }
    let adapter = AGENTS
        .iter()
        .find(|a| a.id == *id)
        .ok_or(Error::other("Adaptador desconhecido"))?;
    Ok(Member {
        role,
        name: name.to_string(),
        adapter,
        guidance,
        permit: None,
    })
}

pub fn team(config: &str) -> io::Result<Vec<Member>> {
    let mut rows = config.lines().peekable();
    let mut members = Vec::new();
    let mut names = std::collections::BTreeSet::new();
    for role in ROLES {
        if let Some(row) = rows.next_if(|row| row.split_ascii_whitespace().next() == Some(role.id))
        {
            let item = member(row, role)?;
            if !names.insert(item.name.clone()) {
                return Err(Error::other("Identidades repetidas"));
            }
            members.push(item);
        } else if role.required() {
            return Err(Error::other("Função obrigatória ausente ou fora de ordem"));
        }
    }
    if rows.next().is_some() {
        return Err(Error::other("Equipa inválida ou fora de ordem"));
    }
    Ok(members)
}

fn safe_path(name: &str) -> bool {
    name.starts_with("src/")
        && name.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('.')
                && part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        })
}

const TESTS: &str = "#[cfg(test)]";

fn is_module(line: &str) -> bool {
    line.strip_prefix("mod ").is_some_and(|name| {
        name.strip_suffix(';')
            .or(name.strip_suffix(" {"))
            .is_some_and(|name| name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'))
    })
}

fn only_test_modules(text: &str) -> bool {
    let mut lines = text.lines().filter(|line| !line.is_empty());
    while let Some(line) = lines.next() {
        let Some(module) = lines.next().filter(|module| is_module(module)) else {
            return false;
        };
        if line != TESTS || module.ends_with('{') && !lines.any(|line| line == "}") {
            return false;
        }
    }
    true
}

// Relies on rustfmt layout. Any other layout is refused, never guessed.
fn split(source: &str) -> io::Result<(&str, &str)> {
    let Some(start) = source.find(&format!("\n{TESTS}\n")) else {
        return Ok((source, ""));
    };
    let end = source[..start].trim_end_matches('\n').len();
    if source[..end].trim().is_empty() || !only_test_modules(&source[start..]) {
        return Err(Error::other("Separe os testes do código a editar"));
    }
    Ok(source.split_at(end + 1))
}

fn predicate(text: &str) -> &str {
    let mut depth = 1;
    let end = text.find(|c| {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        depth == 0
    });
    &text[..end.unwrap_or(text.len())]
}

// Code that detects a test build could pass the checks and behave differently later.
fn test_conditions(code: &str) -> usize {
    let text: String = code.split_whitespace().collect();
    let conditions = ["cfg(", "cfg!(", "cfg_attr("]
        .iter()
        .flat_map(|key| text.split(key).skip(1))
        .filter(|rest| {
            predicate(rest)
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|word| word == "test")
        })
        .count();
    conditions + text.matches("#[test]").count()
}

pub fn select(base: &Files, names: &[&str]) -> io::Result<Files> {
    let mut selected = Files::new();
    for &name in names {
        let path = Path::new(name);
        let source = base
            .get(path)
            .ok_or(Error::other("Ficheiro fora do perfil"))?;
        if !safe_path(name) || selected.contains_key(path) {
            return Err(Error::other("Seleção inválida"));
        }
        let (code, _) = split(source)?;
        if code.contains("#[test]") || code.contains(TESTS) {
            return Err(Error::other("Separe os testes do código a editar"));
        }
        selected.insert(path.into(), code.into());
    }
    if selected.values().map(String::len).sum::<usize>() > 32768 {
        return Err(Error::other("Contexto demasiado grande"));
    }
    Ok(selected)
}

pub fn inventory(base: &Files) -> io::Result<String> {
    let mut paths = Vec::new();

    for name in base.keys().filter_map(|path| path.to_str()) {
        if select(base, &[name]).is_ok() {
            paths.push(name);
        }
    }

    paths.sort_unstable();
    let inventory = paths.join("\n");

    if inventory.is_empty() || inventory.len() > 32768 {
        return Err(Error::other("Inventário vazio ou demasiado grande"));
    }

    Ok(inventory)
}

pub fn context(selected: &Files) -> String {
    let mut prompt = String::new();
    for (name, source) in selected {
        prompt.push_str(&format!(
            "FILE {}\n{}\nEND FILE\n",
            name.display(),
            source.trim_end_matches('\n')
        ));
    }
    prompt
}

pub fn task_context(base: &Files, selected: &Files) -> String {
    let (known, new): (Files, Files) = selected
        .clone()
        .into_iter()
        .partition(|(path, _)| base.contains_key(path));
    let mut prompt = context(&known);
    if known.iter().any(|(path, code)| base[path] != *code) {
        prompt.push_str(
            "Test modules are omitted. Keep items that look unused and do not add tests.\n",
        );
    }
    if !new.is_empty() {
        let names = new.keys().map(|path| path.to_string_lossy());
        let names = names.collect::<Vec<_>>().join(", ");
        prompt.push_str(&format!("New files you may create: {names}\n"));
    }
    prompt
}

fn editable<'a>(name: &'a str, allowed: &Files) -> io::Result<&'a Path> {
    let path = Path::new(name);
    if !safe_path(name) || !allowed.contains_key(path) {
        return Err(super::stops::SCOPE.error());
    }
    Ok(path)
}

fn block<'a>(input: &'a str, allowed: &Files) -> io::Result<(&'a Path, &'a str)> {
    let (header, content) = input
        .split_once('\n')
        .ok_or(Error::other("Bloco incompleto"))?;
    let name = header
        .strip_prefix("FILE ")
        .ok_or(Error::other("Cabeçalho inválido"))?;
    let path = editable(name, allowed)?;
    if content.trim().is_empty() {
        return Err(super::stops::SCOPE.error());
    }
    Ok((path, content))
}

fn restore(source: &str, original: &str, code: &str) -> io::Result<String> {
    if test_conditions(code) > test_conditions(original) {
        return Err(super::stops::SCOPE.error());
    }
    let (_, tests) = split(source)?;
    Ok(format!("{code}{tests}"))
}

fn bounded(answer: &str) -> io::Result<()> {
    if answer.len() > 65536
        || answer
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
    {
        return Err(Error::other("Resposta inválida"));
    }
    Ok(())
}

/// Read complete files from an operator's case sheet. Engineers reply with `edits`.
pub fn candidate(base: &Files, selected: &Files, answer: &str) -> io::Result<Files> {
    bounded(answer)?;
    let body = answer
        .strip_suffix("\nEND FILE")
        .ok_or(Error::other("Proposta incompleta"))?;
    let mut remaining = selected.clone();
    let mut files = base.clone();
    for input in body.split("\nEND FILE\n") {
        let (path, code) = block(input, &remaining)?;
        let original = remaining.remove(path).unwrap_or_default();
        files.insert(
            path.into(),
            restore(&base[path], &original, &format!("{code}\n"))?,
        );
    }
    if files == *base {
        return Err(Error::other("Proposta sem alterações"));
    }
    Ok(files)
}
