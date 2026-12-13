use super::project::Files;
use std::{
    io::{self, Error},
    path::Path,
};

const REGISTRY: &str = "src/bootstrap/registry.rs";
const ANCHOR: &str = "pub(super) const AGENTS: &[Adapter] = &[CODEX];";
const TEST: &str = r#"#[test]
fn claude_is_registered_even_when_not_installed() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_factory"))
        .env("PATH", "/nonexistent")
        .args(["agents", "list"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let listing = String::from_utf8(output.stdout).unwrap();
    assert!(listing.contains("claude: ausente (Anthropic)"));
}
"#;

// Only complete, vetted option groups can become executable arguments.
const REQUIRED: &[&str] = &[
    "--print",
    "--restricted",
    "--safe-mode",
    "--disable-slash-commands",
    "--strict-mcp-config",
    "--no-session-persistence",
    "--tools \"\"",
    "--output-format text",
];

const OPTIONAL: &[&str] = &[
    "--system-prompt-snapshot off",
    "--input-format text",
    "--permission-mode dontAsk",
];

pub fn prompt(goal: &str) -> String {
    format!(
        r#"Design a Claude Code CLI argument vector for a Rust adapter that passes plain text on stdin and reads plain text from stdout. Do not call tools. Goal: {goal}
Include every mandatory argument group exactly once. Choose any optional groups that improve deterministic, private automation. Order the groups for safe parsing in the CLI.
Copy each selected group exactly, one per line. Preserve the double quotes in --tools "". Do not include an executable, bullets, code fences, explanations, or blank lines.
Mandatory groups:
{}
Optional groups:
{}"#,
        REQUIRED.join("\n"),
        OPTIONAL.join("\n")
    )
}

fn arguments(answer: &str) -> io::Result<Vec<&str>> {
    let groups: Vec<_> = answer.lines().map(str::trim).collect();
    let unique = groups
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    if unique.len() != groups.len()
        || !REQUIRED.iter().all(|arg| unique.contains(arg))
        || !groups
            .iter()
            .all(|g| REQUIRED.contains(g) || OPTIONAL.contains(g))
    {
        return Err(Error::other("Opções do adaptador fora da política"));
    }
    Ok(groups
        .into_iter()
        .flat_map(str::split_ascii_whitespace)
        .map(|arg| if arg == "\"\"" { "" } else { arg })
        .collect())
}

pub fn candidate(base: &Files, answer: &str) -> io::Result<Files> {
    let mut files = base.clone();
    let registry = files
        .get_mut(Path::new(REGISTRY))
        .ok_or(Error::other("Catálogo em falta"))?;
    if registry.matches(ANCHOR).count() != 1 || registry.contains("id: \"claude\"") {
        return Err(Error::other("Catálogo incompatível"));
    }
    let args = arguments(answer)?
        .iter()
        .map(|arg| format!("        {arg:?},\n"))
        .collect::<String>();
    *registry = registry.replace(
        ANCHOR,
        &format!(
            r#"const CLAUDE: Adapter = Adapter {{
    id: "claude",
    provider: "Anthropic",
    args: &[
{args}    ],
}};

pub(super) const AGENTS: &[Adapter] = &[CODEX, CLAUDE];"#
        ),
    );
    if files
        .insert("tests/claude.rs".into(), TEST.into())
        .is_some()
    {
        return Err(Error::other("Teste existente"));
    }
    files.get_mut(Path::new("README.md")).unwrap().push_str("\n## Claude Code\n\nUse `--agent claude` to explicitly choose Anthropic for a supported task. The factory never falls back to another provider.\n");
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_accepts_the_exact_capability_policy() {
        let valid = REQUIRED.join("\n");
        assert!(prompt("test").contains(&valid));
        assert!(
            arguments(&valid)
                .unwrap()
                .windows(2)
                .any(|p| p == ["--tools", ""])
        );
        assert!(arguments(&format!("{valid}\n--input-format text")).is_ok());
        for bad in [
            format!("{valid}\n--safe-mode"),
            format!("{valid}\n--permission-mode auto"),
            valid.replace("--restricted", "--print"),
            valid.replace("\"\"", "Bash"),
            format!("{valid}\n--add-dir /"),
            String::new(),
        ] {
            assert!(arguments(&bad).is_err());
        }
    }

    #[test]
    fn only_adds_a_new_registration_to_a_known_catalogue() {
        let mut files = Files::from([
            (REGISTRY.into(), ANCHOR.into()),
            ("README.md".into(), String::new()),
        ]);
        let valid = REQUIRED.join("\n");
        assert!(prompt("test").contains(&valid));
        let candidate_files = candidate(&files, &valid).unwrap();
        assert!(candidate_files[Path::new(REGISTRY)].contains("&[CODEX, CLAUDE]"));
        assert!(candidate_files[Path::new("tests/claude.rs")].contains("Anthropic"));
        assert!(candidate(&candidate_files, &valid).is_err());
        files.insert("tests/claude.rs".into(), "preserved".into());
        assert!(candidate(&files, &valid).is_err());
        files.remove(Path::new("tests/claude.rs"));
        files.insert(REGISTRY.into(), format!("id: \"claude\" {ANCHOR}"));
        assert!(candidate(&files, &valid).is_err());
        assert!(candidate(&Files::new(), &valid).is_err());
    }
}
