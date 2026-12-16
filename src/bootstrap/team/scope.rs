use super::super::{
    AGENTS, Adapter, Files,
    roles::{ROLES, Role},
};
use std::{
    io::{self, Error},
    path::Path,
};

pub struct Member {
    pub role: &'static Role,
    pub name: String,
    pub adapter: &'static Adapter,
    pub guidance: String,
    pub(super) skills: String,
    pub(super) team_sha256: String,
    pub(super) preferences: Vec<(std::path::PathBuf, String)>,
    pub(super) project_skills: Vec<(std::path::PathBuf, String)>,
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

fn member(row: &str, role: &'static Role, team_sha256: &str) -> io::Result<Member> {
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
        skills: String::new(),
        team_sha256: team_sha256.into(),
        preferences: Vec::new(),
        project_skills: Vec::new(),
        permit: None,
    })
}

pub fn team(config: &str) -> io::Result<Vec<Member>> {
    let digest = crate::bootstrap::skills::sha256(config).map_err(Error::other)?;
    let mut rows = config.lines().peekable();
    let mut members = Vec::new();
    let mut names = std::collections::BTreeSet::new();
    for role in ROLES {
        if let Some(row) = rows.next_if(|row| row.split_ascii_whitespace().next() == Some(role.id))
        {
            let item = member(row, role, &digest)?;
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
        if source.contains("#[test]") || source.contains("#[cfg(test)]") {
            return Err(Error::other("Separe os testes do código a editar"));
        }
        selected.insert(path.into(), source.clone());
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

fn block<'a>(input: &'a str, allowed: &Files) -> io::Result<(&'a Path, &'a str)> {
    let (header, content) = input
        .split_once('\n')
        .ok_or(Error::other("Bloco incompleto"))?;
    let name = header
        .strip_prefix("FILE ")
        .ok_or(Error::other("Cabeçalho inválido"))?;
    if !safe_path(name) || !allowed.contains_key(Path::new(name)) || content.trim().is_empty() {
        return Err(super::stops::SCOPE.error());
    }
    Ok((Path::new(name), content))
}

pub fn candidate(base: &Files, selected: &Files, answer: &str) -> io::Result<Files> {
    if answer.len() > 65536
        || answer
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
    {
        return Err(Error::other("Resposta inválida"));
    }
    let body = answer
        .strip_suffix("\nEND FILE")
        .ok_or(Error::other("Proposta incompleta"))?;
    let mut remaining = selected.clone();
    let mut files = base.clone();
    for input in body.split("\nEND FILE\n") {
        let (path, code) = block(input, &remaining)?;
        remaining.remove(path);
        files.insert(path.into(), format!("{code}\n"));
    }
    if files == *base {
        return Err(Error::other("Proposta sem alterações"));
    }
    Ok(files)
}
