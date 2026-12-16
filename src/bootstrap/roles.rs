pub(super) struct Role {
    pub id: &'static str,
    pub title: &'static str,
    pub practice: &'static str,
    pub(super) adapter: &'static str,
}

impl Role {
    pub fn default_name(&self) -> String {
        format!("{}-01", self.id)
    }

    pub fn required(&self) -> bool {
        matches!(self.id, "engineer" | "reviewer")
    }
}

// Declaration order is execution order. Provider selection is only a template default.
pub(super) const ROLES: &[Role] = &[
    Role {
        id: "product",
        title: "Product Engineer",
        practice: "Turn the goal into an observable acceptance criterion. Flag ambiguous scope and avoid extra requirements.",
        adapter: "codex",
    },
    Role {
        id: "architect",
        title: "Software Architect",
        practice: "Identify the smallest compatible change in the selected files. Reuse existing interfaces and flag missing context.",
        adapter: "claude",
    },
    Role {
        id: "engineer",
        title: "Software Engineer",
        practice: "Make the failing case pass with the smallest maintainable change. Reuse existing code and avoid unrelated edits or new dependencies.",
        adapter: "codex",
    },
    Role {
        id: "qa",
        title: "QA Engineer",
        practice: "Propose a regression case with concrete input and expected output. Check edge cases and reject weakened tests.",
        adapter: "codex",
    },
    Role {
        id: "security",
        title: "Security Engineer",
        practice: "Check input validation, sensitive data and least privilege. Check process lifetime, environment and output privacy for startup probes. Reject unsafe access or weakened safeguards.",
        adapter: "claude",
    },
    Role {
        id: "reviewer",
        title: "Code Reviewer",
        practice: "Check correctness, compatibility, duplication and unnecessary complexity. Reject changes beyond the goal.",
        adapter: "claude",
    },
    Role {
        id: "release",
        title: "Release Engineer",
        practice: "Draft a release note with user impact, compatibility and rollback. Leave publication to the operator.",
        adapter: "codex",
    },
];

pub fn list() -> String {
    ROLES
        .iter()
        .map(|role| {
            let kind = if role.required() {
                "required"
            } else {
                "optional"
            };
            format!("{} [{kind}] {} — {}\n", role.id, role.title, role.practice)
        })
        .collect()
}

pub fn template(preset: &str) -> Option<String> {
    let full = match preset {
        "default" => false,
        "full" => true,
        _ => return None,
    };
    Some(
        ROLES
            .iter()
            .filter(|role| full || role.required())
            .map(|role| format!("{} {} {}\n", role.id, role.default_name(), role.adapter))
            .collect(),
    )
}
