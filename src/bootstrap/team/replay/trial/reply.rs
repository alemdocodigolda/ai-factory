use super::{Error, io, plan};

pub(super) const REVIEW: &str = "Review this proposed file against the goal. Reply with exactly one decision on its own line: APPROVE if it meets the goal and preserves existing behaviour, otherwise REQUEST_CHANGES. No Markdown or explanation.";

pub(super) fn refused(answer: &str) -> bool {
    token(answer) == "REQUEST_CHANGES"
}

fn token(line: &str) -> &str {
    let line = line.trim_matches(' ');
    for wrapper in ["**", "`"] {
        if let Some(inner) = line
            .strip_prefix(wrapper)
            .and_then(|s| s.strip_suffix(wrapper))
        {
            return inner;
        }
    }
    line
}

// Free prose can contradict the first line. Only store known, consistent reasons.
pub(super) fn review(answer: &str) -> Option<(&str, Option<&'static str>)> {
    let mut lines = answer.lines();
    let decision = token(lines.next()?);
    let reason = match (decision, lines.next()) {
        ("APPROVE" | "REQUEST_CHANGES", None) => None,
        ("APPROVE", Some("All requirements met.")) => Some("requirements_met"),
        ("APPROVE", Some("No issues found.")) => Some("no_issues"),
        ("REQUEST_CHANGES", Some("Requirements not met.")) => Some("unmet_requirements"),
        ("REQUEST_CHANGES", Some("Compatibility regression.")) => Some("regression"),
        _ => return None,
    };
    lines.next().is_none().then_some((decision, reason))
}

fn unfence(source: &str) -> Option<&str> {
    if !source.starts_with("```") {
        return Some(source);
    }
    let (opening, body) = source.split_once('\n')?;
    match opening {
        "```" | "```rust" | "```js" | "```javascript" => body.strip_suffix("\n```"),
        _ => None,
    }
}

pub(super) fn test_source(answer: &str, guided: bool) -> io::Result<&str> {
    if guided {
        return plan::qa::case(answer);
    }
    let (header, body) = answer
        .split_once('\n')
        .ok_or(Error::other("Teste em falta"))?;
    let source = unfence(body).ok_or(Error::other("Bloco inválido"))?;
    if token(header.trim_end_matches('\r')) != "ACCEPTANCE"
        || source
            .lines()
            .any(|line| matches!(token(line), "ACCEPTANCE" | "REQUEST_CHANGES" | "APPROVE"))
    {
        return Err(Error::other("Resposta de QA ambígua"));
    }
    plan::qa::validate_source(source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_requires_one_whole_decision_and_a_consistent_reason() {
        assert_eq!(
            review(" **APPROVE** \r\nNo issues found."),
            Some(("APPROVE", Some("no_issues")))
        );
        assert_eq!(review("`REQUEST_CHANGES`"), Some(("REQUEST_CHANGES", None)));
        assert!(refused("**REQUEST_CHANGES**"));
        assert!(!refused("APPROVE\nREQUEST_CHANGES"));
        for bad in [
            "",
            "**APPROVE",
            "`APPROVE**",
            "NOT APPROVE",
            "APPROVE\nREQUEST_CHANGES",
            "APPROVE\nNo issues found.\nPRIVATE",
            "APPROVE\u{200b}",
        ] {
            assert_eq!(review(bad), None);
        }
    }

    #[test]
    fn only_the_qa_envelope_may_change() {
        let body = "  #[test]\nfn sample() {}\n";
        for language in ["", "rust", "js", "javascript"] {
            let answer = format!("`ACCEPTANCE`\n```{language}\n{body}\n```");
            assert_eq!(test_source(&answer, false).unwrap(), body);
            assert!(test_source(&answer, true).is_err());
        }
        let raw = format!("ACCEPTANCE\n{body}");
        assert_eq!(test_source(&raw, true).unwrap(), body);
        assert_eq!(test_source(&raw, false).unwrap(), body);
        for bad in [
            "",
            "APPROVE\nfoo",
            "ACCEPTANCE\n",
            "ACCEPTANCE\n```sh\nfoo\n```",
            "ACCEPTANCE\n```rust\nfoo",
            "ACCEPTANCE\n```js\na\n```\n```js\nb\n```",
            "ACCEPTANCE\nfoo\n**REQUEST_CHANGES**",
            "ACCEPTANCE\nfoo\n`ACCEPTANCE`",
            "ACCEPTANCE\nfoo\x00",
        ] {
            assert!(test_source(bad, false).is_err(), "{bad:?}");
        }
        let large = "x".repeat(32769);
        assert!(test_source(&format!("ACCEPTANCE\n```\n{large}\n```"), false).is_err());
    }
}
