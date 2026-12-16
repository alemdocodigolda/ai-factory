mod assets;
#[cfg(test)]
mod tests;

use assets::{NOTICE, REFERENCES, SKILLS, SOURCES, UNAVAILABLE};
use std::{collections::BTreeSet, process::ExitCode};

pub(super) const VERSION: &str = "v1";
const CATALOGUE_SHA256: &str = "021459b1f6355da8a1823b9a70b59e1eaeb12f38bc8dd759c618b689fb0a266a";

#[derive(Clone, Copy)]
struct Skill {
    id: &'static str,
    policy: &'static str,
    instructions: &'static str,
    reference: Option<&'static str>,
}

pub fn list() -> ExitCode {
    match catalogue(SKILLS, REFERENCES) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(reason) => {
            eprintln!("{reason}");
            ExitCode::FAILURE
        }
    }
}

fn catalogue(skills: &[Skill], references: &[(&str, &str)]) -> Result<String, &'static str> {
    let mut ids = BTreeSet::new();
    let names = skills
        .iter()
        .map(|skill| skill.id)
        .chain(UNAVAILABLE.iter().map(|item| item.0));
    for name in names {
        if !ids.insert(name) {
            return Err("ID de skill repetido");
        }
    }

    let mut output = format!("Factory skills {VERSION} · {SOURCES}");
    for skill in skills {
        let text = skill.content(references)?;
        let digest = sha256(&text)?;
        output.push_str(&format!(
            "{} {} sha256={digest}\n{text}\n",
            skill.id, skill.policy
        ));
    }
    for &(id, state, digest) in UNAVAILABLE {
        output.push_str(&format!(
            "{id} {state} default=no roles=none trigger=none source-sha256={digest}\n"
        ));
    }
    output.push_str(NOTICE);
    if sha256(&output)? != CATALOGUE_SHA256 {
        return Err("SHA-256 do catálogo de skills inválido");
    }
    Ok(output)
}

pub(super) fn defaults(role: &str) -> impl Iterator<Item = &str> {
    SKILLS
        .iter()
        .filter(move |s| {
            s.policy
                .split_ascii_whitespace()
                .any(|field| field == "default=yes")
                && s.supports(role)
        })
        .map(|s| s.id)
}

pub(super) fn portable(role: &str, id: &str) -> Result<(String, String), &'static str> {
    let skill = SKILLS.iter().find(|s| s.id == id).ok_or("invalid_skill")?;
    if !skill.supports(role) {
        return Err("invalid_skill");
    }
    catalogue(SKILLS, REFERENCES)?;
    let text = skill.content(REFERENCES)?;
    let digest = sha256(&text)?;
    Ok((text, digest))
}

pub(super) fn requirements(id: &str) -> Option<&'static str> {
    SKILLS
        .iter()
        .find(|s| s.id == id)?
        .policy
        .split_ascii_whitespace()
        .find_map(|field| field.strip_prefix("requires="))
}

pub(super) struct Instruction {
    pub text: String,
    pub digest: String,
    pub shared: Option<String>,
}

pub(super) fn effective(role: &str, id: &str) -> Result<Instruction, &'static str> {
    let (text, digest) = portable(role, id)?;
    if id == "pstack/tdd" && defaults(role).any(|s| s == "ub-mode") {
        // UB Mode already covers the failing test, minimal fix and verification gap.
        let mut extra = String::new();
        if role != "qa" {
            extra.push_str("Choose one public behaviour and concrete input. ");
        }
        extra.push_str(
            "Check the exact assertion and its failure reason, then check adjacent cases.",
        );
        return Ok(Instruction {
            digest: sha256(&extra)?,
            text: extra,
            shared: Some(digest),
        });
    }
    Ok(Instruction {
        text,
        digest,
        shared: None,
    })
}

impl Skill {
    fn supports(&self, role: &str) -> bool {
        self.policy.starts_with("[portable] ")
            && self
                .policy
                .split_ascii_whitespace()
                .find_map(|field| field.strip_prefix("roles="))
                .is_some_and(|roles| roles.split(',').any(|allowed| allowed == role))
    }

    fn content(&self, references: &[(&str, &str)]) -> Result<String, &'static str> {
        if self.instructions.trim().is_empty() {
            return Err("Instruções de skill vazias");
        }
        let mut text = self.instructions.to_owned();
        if let Some(path) = self.reference {
            let (_, note) = references
                .iter()
                .find(|(name, _)| *name == path)
                .ok_or("Referência de skill em falta")?;
            text.push_str(&format!("\nref={path} {note}"));
        }
        Ok(text)
    }
}

pub(super) fn reserved(name: &str) -> bool {
    matches!(name, "project" | "pstack")
        || SKILLS
            .iter()
            .map(|s| s.id)
            .chain(UNAVAILABLE.iter().map(|s| s.0))
            .any(|id| id.rsplit('/').next() == Some(name))
}

pub(super) fn sha256(text: &str) -> Result<String, &'static str> {
    // CommonCrypto is in macOS libSystem. Listing must not start shasum.
    unsafe extern "C" {
        fn CC_SHA256(data: *const std::ffi::c_void, len: u32, md: *mut u8) -> *mut u8;
    }
    let len = u32::try_from(text.len()).map_err(|_| "Conteúdo de skill demasiado longo")?;
    let mut digest = [0; 32];
    // SAFETY: the input lives for len bytes and SHA-256 writes 32 bytes to a separate buffer.
    let result = unsafe { CC_SHA256(text.as_ptr().cast(), len, digest.as_mut_ptr()) };
    if result != digest.as_mut_ptr() {
        return Err("Falha ao calcular SHA-256");
    }
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}
