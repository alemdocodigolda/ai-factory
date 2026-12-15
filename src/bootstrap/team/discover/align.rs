//! Only explicit operator decisions cross from discovery into a supervised selection.
use super::{GUIDES, INSTRUCTIONS, Inventory, LOCKS};
use crate::bootstrap::team::{
    Profile, eligibility,
    evidence::{bounded, field, open_regular, require, valid_digest},
    preview::Job,
    project, scope,
};
use std::{
    ffi::OsString,
    fs::File,
    io::{self, Error, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    process::ExitCode,
};

const INVALID: &str = "Confirme a origem, o perfil e as seis decisões.";
const GUIDE: &str = "
Reveja as fontes. Registe uma escolha por linha num ficheiro UTF-8 privado (modo 600).
profile=rust | node | review
source=manual ou um ficheiro de instruções ou guia reconhecido
manager=none | cargo | npm | pnpm | yarn | bun
limit=none | local | codex@OpenAI | claude@Anthropic | codex@OpenAI,claude@Anthropic
security=required | optional
guidance=uma linha aprovada para todos os agentes, sem dados privados

Use --decisions <ficheiro> para rever. O perfil review permite apenas registar as decisões.";

pub(in crate::bootstrap) fn start(args: &[OsString]) -> ExitCode {
    let [project, path, rest @ ..] = args else {
        return ExitCode::from(2);
    };
    if project != "--project" {
        return ExitCode::from(2);
    }
    let root = Path::new(path);
    let result = match rest {
        [] => Inventory::read(root).map(|inventory| {
            inventory.report();
            println!("{GUIDE}");
        }),
        [flag, file] if flag == "--decisions" => review(root, Path::new(file), None),
        [flag, file, approve, id] if flag == "--decisions" && approve == "--approve" => {
            review(root, Path::new(file), Some(id))
        }
        _ => return ExitCode::from(2),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Alinhamento interrompido. {error}");
            ExitCode::FAILURE
        }
    }
}

fn read(path: &Path) -> io::Result<String> {
    let file = open_regular(path, File::options().read(true))?;
    require(
        file.metadata()?.mode() & 0o077 == 0,
        "O ficheiro deve ser privado (modo 600).",
    )?;
    bounded(&file, 4096)
}

fn review(root: &Path, file: &Path, approval: Option<&OsString>) -> io::Result<()> {
    let text = read(file)?;
    let decisions = Decisions::parse(&text)?;
    let id = decisions.bind(root, &text)?;
    let Some(approval) = approval else {
        decisions.describe()?;
        println!("review_sha256={id}");
        return Ok(());
    };
    require(
        approval == id.as_str(),
        "A aprovação não corresponde à revisão atual.",
    )?;
    let path = project::factory_dir(root)?.join(format!("align-{id}.txt"));
    File::options()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path)?
        .write_all(text.as_bytes())?;
    println!("alignment_sha256={id}");
    Ok(())
}

struct Decisions<'a> {
    profile: &'a str,
    source: &'a str,
    manager: &'a str,
    limit: Vec<&'a str>,
    security: &'a str,
    guidance: &'a str,
}

impl<'a> Decisions<'a> {
    fn parse(text: &'a str) -> io::Result<Self> {
        require(text.lines().count() == 6, INVALID)?;
        let decisions = Self {
            profile: field(text, "profile")?,
            source: field(text, "source")?,
            manager: field(text, "manager")?,
            limit: eligibility::routes(field(text, "limit")?).ok_or(Error::other(INVALID))?,
            security: field(text, "security")?,
            guidance: field(text, "guidance")?,
        };
        decisions.validate()
    }

    fn validate(self) -> io::Result<Self> {
        require(
            matches!(self.security, "required" | "optional"),
            "Valor de security inválido.",
        )?;
        require(
            matches!(
                self.manager,
                "none" | "cargo" | "npm" | "pnpm" | "yarn" | "bun"
            ),
            "Gestor de pacotes inválido.",
        )?;
        require(
            !self.guidance.trim().is_empty(),
            "Falta a orientação para os agentes.",
        )?;
        self.note("")?;
        Ok(self)
    }

    fn describe(&self) -> io::Result<()> {
        println!(
            "profile={}\nsource={}\nmanager={}\nlimit={}\nsecurity={}\nguidance_sha256={}",
            self.profile,
            self.source,
            self.manager,
            self.limit.join(","),
            self.security,
            project::sha256(self.guidance.as_bytes())?
        );
        Ok(())
    }

    fn profile(&self) -> io::Result<Option<Profile>> {
        match self.profile {
            "rust" => Ok(Some(Profile::Rust)),
            "node" => Ok(Some(Profile::Node)),
            "review" => Ok(None),
            _ => Err(Error::other(INVALID)),
        }
    }

    fn check(&self, inventory: &Inventory) -> io::Result<()> {
        if let Some(profile) = self.profile()? {
            require(
                inventory.profile_possible(profile),
                "Perfil incompatível com a estrutura. Confirme a raiz ou use profile=review.",
            )?;
        }
        if self.source != "manual" {
            require(
                INSTRUCTIONS.contains(&self.source) || GUIDES.contains(&self.source),
                "Fonte de instruções desconhecida.",
            )?;
            require(
                inventory.documents.contains_key(Path::new(self.source)),
                "A fonte escolhida está ausente ou não pôde ser lida.",
            )?;
        }
        Ok(())
    }

    fn bind(&self, root: &Path, text: &str) -> io::Result<String> {
        let inventory = Inventory::read(root)?;
        self.check(&inventory)?;
        let mut bytes = root.canonicalize()?.as_os_str().as_encoded_bytes().to_vec();
        bytes.extend(b"\0alignment-v1\0");
        bytes.extend(inventory.policy_digest()?.as_bytes());
        bytes.extend(text.as_bytes());
        project::sha256(&bytes)
    }

    fn note(&self, existing: &str) -> io::Result<String> {
        let mut note = self.guidance.to_owned();
        if self.manager != "none" {
            note.push_str(&format!(" Package manager: {}.", self.manager));
        }
        if !existing.is_empty() {
            note.push(' ');
            note.push_str(existing);
        }
        scope::project_guidance(&note)
    }

    fn apply(&self, job: &mut Job<'_>) -> io::Result<()> {
        require(self.profile()? == Some(job.profile()), INVALID)?;
        let members = match job {
            Job::Plan(_, members) | Job::Qa(_, _, members) => members,
            Job::Run(run, _, protected) => {
                *protected |= self.security == "required";
                &mut run.members
            }
        };
        for member in members {
            let route = eligibility::destination(member.adapter).ok_or(Error::other(INVALID))?;
            require(self.limit.contains(&route), INVALID)?;
            member.guidance = self.note(member.note())?;
        }
        Ok(())
    }
}

impl Inventory {
    // Bind reviewed documents and conflicts, not incidental source or test counts.
    fn policy_digest(mut self) -> io::Result<String> {
        for &name in LOCKS {
            if self.markers.contains(name) {
                self.documents.insert(name.into(), String::new());
            }
        }
        for &name in &self.incomplete {
            self.documents
                .insert(format!("incomplete/{name}").into(), String::new());
        }
        for name in ["AGENTS.md", "CLAUDE.md"] {
            if let Some(count) = self.counts.get(name) {
                self.documents
                    .insert(format!("nested/{name}").into(), count.to_string());
            }
        }
        project::digest(&self.documents)
    }
}

pub(in crate::bootstrap::team) fn apply(
    root: &Path,
    id: &str,
    job: &mut Job<'_>,
) -> io::Result<()> {
    require(valid_digest(id), INVALID)?;
    let local = root.join(".factory");
    require(local.symlink_metadata()?.is_dir(), INVALID)?;
    let text = read(&local.join(format!("align-{id}.txt")))?;
    let decisions = Decisions::parse(&text)?;
    require(decisions.bind(root, &text)? == id, INVALID)?;
    decisions.apply(job)?;
    println!("alignment_sha256={id}");
    Ok(())
}
