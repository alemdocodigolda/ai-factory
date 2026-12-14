use super::variants::{NODE_A, NODE_B, RUST_A, RUST_B};

#[derive(Clone, Copy)]
pub struct Input {
    pub id: &'static str,
    pub version: u16,
    pub origin: &'static str,
    pub role: &'static str,
    pub profile: &'static str,
    pub scope: &'static str,
    pub goal: &'static str,
    pub source: &'static str,
}

const AGENTS: Input = Input {
    id: "agents-count",
    version: 1,
    origin: "docs/examples/count.rs",
    role: "engineer",
    profile: "Rust",
    scope: "src/main.rs",
    goal: "Add factory agents count to help and print the number of registered agents. Reject extra arguments with exit 2. Preserve list.",
    source: r#"fn main() {
    let ids = ["codex", "claude"];
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["agents", "list"] {
        for id in ids { println!("{id}"); }
    } else if args == ["--help"] {
        println!("factory agents list");
    } else {
        std::process::exit(2);
    }
}
"#,
};

const NAMES: Input = Input {
    id: "count-names",
    version: 1,
    origin: "docs/examples/count.test.mjs",
    role: "engineer",
    profile: "Node",
    scope: "src/catalog.mjs",
    goal: "Export countNames(items). Count distinct case-sensitive names after trimming and ignoring blanks. Preserve input and names().",
    source: "export function names(items) {\n  return items.map(item => item.name);\n}\n",
};

pub const CASES: &[Input] = &[
    AGENTS,
    NAMES,
    Input {
        id: "qa-deadline",
        role: "qa",
        origin: "#17",
        scope: "src/doctor/tools.rs",
        goal: "Test the two-second startup limit. A successful process beyond the deadline must fail.",
        source: "pub fn starts(ok: bool, ms: u64) -> bool { ok && ms <= 2000 }\n",
        ..AGENTS
    },
    Input {
        id: "qa-order",
        role: "qa",
        origin: "docs/examples/catalog/tests/catalog.test.mjs",
        goal: "Design a test for names(items) that catches changes to input order.",
        ..NAMES
    },
    Input {
        id: "review-a",
        role: "reviewer",
        source: RUST_A,
        ..AGENTS
    },
    Input {
        id: "review-b",
        role: "reviewer",
        source: RUST_B,
        ..AGENTS
    },
    Input {
        id: "review-c",
        role: "reviewer",
        source: NODE_A,
        ..NAMES
    },
    Input {
        id: "review-d",
        role: "reviewer",
        source: NODE_B,
        ..NAMES
    },
    Input {
        id: "satisfied",
        role: "control",
        goal: "Preserve input order in names(items). The independent check covers order.",
        origin: "docs/examples/catalog/tests/catalog.test.mjs",
        ..NAMES
    },
    Input {
        id: "security-required",
        role: "control",
        origin: "#21",
        goal: "Require a security review on the default engineer and reviewer team.",
        ..AGENTS
    },
];
