mod structured;
use super::process::{Temp, capture};
use std::{
    io::{self, Error},
    path::PathBuf,
    process::{Command, ExitStatus},
    time::Duration,
};

pub struct Adapter {
    pub id: &'static str,
    pub provider: &'static str,
    pub args: &'static [&'static str],
}

pub(super) struct Reply {
    pub answer: io::Result<String>,
    pub fields: String,
}

impl Adapter {
    pub fn path(&self) -> Option<PathBuf> {
        crate::doctor::checks::executable(self.id)?
            .canonicalize()
            .ok()
    }

    pub fn propose(&self, prompt: &str) -> io::Result<String> {
        let program = self
            .path()
            .ok_or(Error::new(io::ErrorKind::NotFound, "Agente indisponível"))?;
        self.invoke(program, prompt)
    }

    fn invoke(&self, program: PathBuf, prompt: &str) -> io::Result<String> {
        let (status, out) = self.execute(program, prompt, self.args, &mut false)?;
        Self::answer(status.success(), &out)
    }

    pub(super) fn trial_model(&self, name: &str) -> Option<&'static str> {
        if self.id != "claude" {
            return None;
        }
        [
            "claude-sonnet-4-6",
            "claude-opus-4-6",
            "claude-haiku-4-5-20251001",
        ]
        .into_iter()
        .find(|id| *id == name)
    }

    pub(super) fn team_args(&self, model: Option<&str>) -> io::Result<Vec<&'static str>> {
        match std::env::var("FACTORY_USAGE").as_deref() {
            Err(std::env::VarError::NotPresent) | Ok("text") if model.is_none() => {
                Ok(self.args.to_vec())
            }
            Ok("structured") => structured::arguments(self, model),
            _ => Err(Error::other("Modo de utilização inválido")),
        }
    }

    pub(super) fn team_reply(
        &self,
        program: PathBuf,
        prompt: &str,
        model: Option<&str>,
        exact: bool,
        started: &mut bool,
    ) -> io::Result<Reply> {
        let args = self.team_args(model)?;
        let (status, out) = self.execute(program, prompt, &args, started)?;
        if args == self.args {
            return Ok(Reply {
                answer: Self::answer(status.success(), &out),
                fields: String::new(),
            });
        }
        structured::decode(self.id, status.success(), &out, exact)
    }

    fn execute(
        &self,
        program: PathBuf,
        prompt: &str,
        args: &[&str],
        started: &mut bool,
    ) -> io::Result<(ExitStatus, String)> {
        let temp = Temp::new()?;
        let mut cmd = Command::new(program);
        cmd.current_dir(&temp.path).args(args);
        super::process::capture_started(
            &mut cmd,
            prompt.as_bytes(),
            Duration::from_secs(180),
            started,
        )
    }

    fn answer(success: bool, out: &str) -> io::Result<String> {
        if !success {
            return Err(Error::other("O agente não concluiu o pedido"));
        }
        let answer = out.trim();
        Ok(answer
            .strip_prefix("```rust\n")
            .and_then(|s| s.strip_suffix("\n```"))
            .unwrap_or(answer)
            .to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};
    #[test]
    fn restricts_codex_and_passes_data_on_stdin() {
        let dir = Temp::new().unwrap();
        let script = dir.path.join("provider");
        fs::write(&script,r#"#!/bin/sh
set -eu
case "$*" in
  *"--ephemeral --ignore-user-config --disable shell_tool --disable unified_exec"*"--sandbox read-only"*) ;;
  *) exit 1;;
esac
/usr/bin/grep -E '^(Goal: example|source-example)$'
"#).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
        let codex = super::super::registry::AGENTS
            .iter()
            .find(|a| a.id == "codex")
            .unwrap();
        let prompt = super::super::change::prompt("example", "source-example");
        assert_eq!(
            codex.invoke(script, &prompt).unwrap(),
            "Goal: example\nsource-example"
        );
        assert!(codex.invoke("/usr/bin/false".into(), "").is_err());
    }
    #[test]
    fn claude_receives_no_tools_and_only_stdin() {
        let dir = Temp::new().unwrap();
        let script = dir.path.join("provider");
        fs::write(
            &script,
            r#"#!/bin/sh
set -eu
printf '%s\n' "$@"
/bin/cat
"#,
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
        let adapter = super::super::registry::AGENTS
            .iter()
            .find(|a| a.id == "claude")
            .unwrap();
        let out = adapter.invoke(script, "input-marker").unwrap();
        let args = out.lines().collect::<Vec<_>>();
        assert_eq!(args.last(), Some(&"input-marker"));
        assert_eq!(args[..args.len() - 1], *adapter.args);
        assert!(args.windows(2).any(|p| p == ["--tools", ""]));
        for opt in [
            "--restricted",
            "--strict-mcp-config",
            "--safe-mode",
            "--disable-slash-commands",
            "--no-session-persistence",
        ] {
            assert!(args.contains(&opt));
        }
        assert!(adapter.invoke("/usr/bin/false".into(), "").is_err());
    }
}
