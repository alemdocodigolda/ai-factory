mod structured;
use super::{barrier, process::capture};
use std::{
    io::{self, Error},
    path::PathBuf,
    process::ExitStatus,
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
        let (status, out) = self.execute(program, prompt, self.args)?;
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
    ) -> io::Result<Reply> {
        let args = self.team_args(model)?;
        let (status, out) = self.execute(program, prompt, &args)?;
        let mut reply = if args == self.args {
            Reply {
                answer: Self::answer(status.success(), &out),
                fields: String::new(),
            }
        } else {
            structured::decode(self.id, status.success(), &out, exact)?
        };
        reply.answer = reply.answer.map_err(|error| self.cause(&out, error));
        Ok(reply)
    }

    // Claude Code prints these errors as its result. Only a fixed cause leaves this function.
    fn cause(&self, out: &str, error: Error) -> Error {
        const SIGN_IN: &[&str] = &[
            "API Error: 401",
            "Not logged in",
            "Login expired",
            "Login reached its time limit",
            "Authentication required",
            "OAuth token revoked",
            "OAuth session expired",
        ];
        const LIMIT: &[&str] = &["You've hit your ", "Request rejected (429)"];
        let shows = |known: &[&str]| self.id == "claude" && known.iter().any(|s| out.contains(s));
        if shows(SIGN_IN) {
            return io::ErrorKind::NotConnected.into();
        }
        if shows(LIMIT) {
            return io::ErrorKind::QuotaExceeded.into();
        }
        error
    }

    fn execute(
        &self,
        program: PathBuf,
        prompt: &str,
        args: &[&str],
    ) -> io::Result<(ExitStatus, String)> {
        let mut client = barrier::client(self.id, &program)?;
        let command = client.command.args(args);
        let result = capture(command, prompt.as_bytes(), Duration::from_secs(180));
        client.finish();
        result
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
    use super::super::process::Temp;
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
    #[test]
    fn a_failed_claude_call_keeps_only_a_known_cause() {
        let dir = Temp::new().unwrap();
        let script = dir.path.join("provider");
        let kind = |id: &str, code: u8, text: &str| {
            fs::write(
                &script,
                format!("#!/bin/sh\necho \"{text}\"\nexit {code}\n"),
            )
            .unwrap();
            fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
            let agents = super::super::registry::AGENTS;
            let adapter = agents.iter().find(|a| a.id == id).unwrap();
            let reply = adapter.team_reply(script.clone(), "", None, false).unwrap();
            reply.answer.map_err(|error| error.kind())
        };
        use std::io::ErrorKind::{NotConnected, Other, QuotaExceeded};
        let expired = "Failed to authenticate. API Error: 401 PRIVATE";
        assert_eq!(kind("claude", 1, expired), Err(NotConnected));
        assert_eq!(
            kind("claude", 1, "You've hit your session limit"),
            Err(QuotaExceeded)
        );
        assert_eq!(kind("claude", 1, "PRIVATE"), Err(Other));
        assert_eq!(kind("codex", 1, expired), Err(Other));
        assert_eq!(kind("claude", 0, expired), Ok(expired.into()));
    }
}
