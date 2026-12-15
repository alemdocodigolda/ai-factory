use super::super::{
    Profile,
    evidence::{bounded, read_local, validate_id},
};
use super::*;
use std::{
    env,
    io::{Error, Seek},
};

fn checks() -> io::Result<String> {
    let source = [
        include_str!("../../validate.rs"),
        include_str!("../checks.rs"),
        include_str!("../quality.rs"),
        include_str!("../quality/rust.rs"),
    ]
    .join("\0");
    project::sha256(source.as_bytes())
}

fn environment(profile: Profile, stage: &str) -> io::Result<String> {
    let mut data = format!("{}\0{}\0", env::consts::OS, env::consts::ARCH).into_bytes();
    trial::program(&mut data, &env::current_exe()?)?;
    if stage == "run" {
        runtime(profile, &mut data)?;
    }
    project::sha256(&data)
}

fn runtime(profile: Profile, data: &mut Vec<u8>) -> io::Result<()> {
    match profile {
        Profile::Rust => {
            for tool in ["/opt/homebrew/bin/cargo", "/opt/homebrew/bin/rustc"] {
                trial::program(data, &Path::new(tool).canonicalize()?)?;
            }
        }
        Profile::Node => {
            let node =
                crate::doctor::checks::executable("node").ok_or(Error::other("Node ausente"))?;
            trial::program(data, &node.canonicalize()?)?;
        }
    }
    Ok(())
}

pub(super) fn start(file: &mut impl Write, s: &Selection<'_>) -> io::Result<()> {
    let profile = s.job.profile();
    let env = environment(profile, s.stage).unwrap_or_else(|_| "-".into());
    writeln!(
        file,
        "format=1\nselection_sha256={}\nstage={}\nprofile={profile:?}\ncontext_sha256={}\nchecks_sha256={}\nenvironment_sha256={env}\nmax_calls={}",
        s.selection_sha256,
        s.stage,
        s.context_sha256,
        checks()?,
        s.max_calls
    )?;
    for (w, m) in s.workers.iter().zip(s.job.members()) {
        writeln!(
            file,
            "assignment={}\t{}\t{}\t{}\t{}\t{}\t{}",
            w.role,
            m.name,
            m.adapter.id,
            m.adapter.provider,
            w.model.unwrap_or("-"),
            w.identity,
            project::sha256(m.note().as_bytes())?
        )?;
    }
    Ok(())
}

pub(super) fn finish(file: &mut File, root: &Path, outcome: &io::Result<()>) -> io::Result<()> {
    file.rewind()?;
    let text = bounded(file, 65536)?;
    if let Ok(header) = field(&text, "trace") {
        link(file, root, header, outcome.is_ok())?;
    }
    let status = if let Err(error) = outcome {
        stops::record(file, error)?;
        "failed"
    } else {
        "complete"
    };
    writeln!(file, "state={status}")
}

// A failed QA retry must never claim another attempt's review.
fn link(file: &mut File, root: &Path, header: &str, success: bool) -> io::Result<()> {
    let parts = header.split('\t').collect::<Vec<_>>();
    let ["v1", stage, id, plan] = parts.as_slice() else {
        return Err(Error::other("Tentativa inválida"));
    };
    validate_id(id)?;
    let qa = format!("qa-{id}.tsv");
    let (dir, trace, output) = match *stage {
        "plan" => (*id, "stages-v1.tsv", "plan.txt"),
        "qa" => (*plan, qa.as_str(), "review.txt"),
        "run" => (*id, "stages-v1.tsv", "report.txt"),
        _ => return Err(Error::other("Etapa inválida")),
    };
    let digest = |name: &str| {
        read_local(root, dir, name).and_then(|(text, _)| project::sha256(text.as_bytes()))
    };
    let result = if success || *stage == "run" {
        digest(output)?
    } else {
        "-".into()
    };
    writeln!(
        file,
        "stages_sha256={}\nusage_sha256={}\noutput_sha256={result}",
        digest(trace)?,
        digest(&format!("usage-{id}.tsv"))?
    )
}
