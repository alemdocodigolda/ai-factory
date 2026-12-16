mod assets;
#[cfg(test)]
mod tests;

use assets::{NOTICE, REFERENCES, SKILLS, SOURCES, UNAVAILABLE};
use std::{collections::BTreeSet, process::ExitCode};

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

    let mut output = SOURCES.to_owned();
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

impl Skill {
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

fn sha256(text: &str) -> Result<String, &'static str> {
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
