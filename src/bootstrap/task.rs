use super::{change, project::Files, registration};
use std::{io, path::Path};

#[derive(Clone, Copy)]
pub enum Task {
    Version,
    RegisterClaude,
}

impl Task {
    pub fn from_goal(goal: &str) -> Option<Self> {
        if goal.len() > 500 {
            return None;
        }
        match (
            goal.contains("factory version"),
            goal.contains("Claude Code"),
        ) {
            (true, false) => Some(Self::Version),
            (false, true)
                if matches!(goal.trim(), "Regista Claude Code" | "Register Claude Code") =>
            {
                Some(Self::RegisterClaude)
            }
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Version => "factory version",
            Self::RegisterClaude => "register claude",
        }
    }

    pub fn prompt(self, goal: &str, base: &Files) -> String {
        match self {
            Self::Version => change::prompt(goal, &base[Path::new("src/main.rs")]),
            Self::RegisterClaude => registration::prompt(goal),
        }
    }

    pub fn candidate(self, base: &Files, answer: &str) -> io::Result<Files> {
        match self {
            Self::Version => change::candidate(base, answer),
            Self::RegisterClaude => registration::candidate(base, answer),
        }
    }
}
