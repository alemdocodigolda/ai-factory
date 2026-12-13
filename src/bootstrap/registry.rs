use super::agent::Adapter;

const CODEX: Adapter = Adapter {
    id: "codex",
    provider: "OpenAI",
    args: &[
        "--no-daemon",
        "-a",
        "never",
        "exec",
        "--ephemeral",
        "--ignore-user-config",
        "--disable",
        "shell_tool",
        "--disable",
        "unified_exec",
        "-c",
        "web_search=\"disabled\"",
        "--sandbox",
        "read-only",
        "--skip-git-repo-check",
        "--color",
        "never",
        "-",
    ],
};

const CLAUDE: Adapter = Adapter {
    id: "claude",
    provider: "Anthropic",
    args: &[
        "--print",
        "--restricted",
        "--safe-mode",
        "--disable-slash-commands",
        "--strict-mcp-config",
        "--no-session-persistence",
        "--system-prompt-snapshot",
        "off",
        "--input-format",
        "text",
        "--output-format",
        "text",
        "--permission-mode",
        "dontAsk",
        "--tools",
        "",
    ],
};

pub(super) const AGENTS: &[Adapter] = &[CODEX, CLAUDE];
