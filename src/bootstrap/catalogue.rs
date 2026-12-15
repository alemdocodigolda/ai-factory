// The same versioned fixtures are present in an isolated Rust snapshot.
#[path = "../../tests/catalogue/answers.rs"]
pub mod answers;
#[path = "../../tests/catalogue/inputs.rs"]
pub mod inputs;
#[path = "../../tests/catalogue/variants.rs"]
pub mod variants;

use answers::{Answer, KEY};
use inputs::Input;

pub fn canonical_input(case: Input<'_>) -> String {
    [
        case.id,
        &case.version.to_string(),
        case.origin,
        case.role,
        case.profile,
        case.scope,
        case.goal,
        case.source,
    ]
    .join("\0")
}

pub fn verify(case: Input<'_>, key: Answer<'_>, actual: &str) -> Result<(), &'static str> {
    if case.id != key.id {
        return Err("unrelated answer");
    }
    if [key.steps, key.result, key.evidence]
        .iter()
        .any(|s| s.trim().is_empty())
    {
        return Err("missing expectation");
    }
    if !matches!(
        (case.profile, case.scope),
        ("Rust", "src/main.rs" | "src/doctor/tools.rs") | ("Node", "src/catalog.mjs")
    ) {
        return Err("outside fixture scope");
    }
    let leaked = ["PRIVATE", ".factory/"]
        .into_iter()
        .chain([key.evidence, key.steps, key.result])
        .chain(KEY.iter().flat_map(|a| [a.evidence, a.steps, a.result]))
        .any(|secret| case.goal.contains(secret) || case.source.contains(secret));
    if leaked {
        return Err("withheld content");
    }
    if actual != key.sha256 {
        return Err("changed input");
    }
    Ok(())
}
