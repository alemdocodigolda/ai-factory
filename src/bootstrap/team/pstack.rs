use super::plan::Inputs;
use crate::bootstrap::skills::requirements;

enum Action {
    Assign(&'static [&'static str]),
    Suggest(u8),
}

struct Rule {
    id: &'static str,
    en: &'static str,
    pt: &'static str,
    aliases: &'static [&'static str],
    action: Action,
}

const RULES: &[Rule] = &[
    Rule {
        id: "pstack/architect",
        en: "architecture",
        pt: "arquitetura",
        aliases: &["design", "architect"],
        action: Action::Assign(&["architect"]),
    },
    Rule {
        id: "pstack/tdd",
        en: "regression test",
        pt: "teste de regressão",
        aliases: &[
            "testable bug",
            "bug testável",
            "testable regression",
            "regressão testável",
            "tdd",
        ],
        action: Action::Assign(&["qa", "engineer"]),
    },
    Rule {
        id: "pstack/poteto-mode",
        en: "intermittent failure",
        pt: "falha intermitente",
        aliases: &[
            "intermittent regression",
            "regressão intermitente",
            "poteto mode",
        ],
        action: Action::Assign(&["engineer"]),
    },
    Rule {
        id: "pstack/blast-radius",
        en: "impact review",
        pt: "análise de impacto",
        aliases: &["blast radius", "impact analysis", "revisão de impacto"],
        action: Action::Assign(&["reviewer"]),
    },
    Rule {
        id: "pstack/interrogate",
        en: "independent review",
        pt: "revisão independente",
        aliases: &["interrogate"],
        action: Action::Suggest(2),
    },
    Rule {
        id: "pstack/arena",
        en: "compare alternatives",
        pt: "comparar alternativas",
        aliases: &["arena"],
        action: Action::Suggest(3),
    },
    Rule {
        id: "pstack/swarm",
        en: "parallel tasks",
        pt: "tarefas paralelas",
        aliases: &["swarm"],
        action: Action::Suggest(3),
    },
    Rule {
        id: "pstack/reflect",
        en: "lessons learned",
        pt: "lições aprendidas",
        aliases: &["reflect"],
        action: Action::Suggest(3),
    },
];

#[derive(Clone, Copy)]
pub(super) struct Practice {
    pub id: &'static str,
    pub reason: &'static str,
    roles: &'static [&'static str],
}

impl Practice {
    pub(super) fn applies(self, role: &str) -> bool {
        self.roles.contains(&role)
    }
}

impl Inputs {
    pub(super) fn practice(&self, en: bool) -> Option<Practice> {
        choose(&self.issue.goal, en)
    }
}

fn unsupported(title: &str) -> bool {
    title
        .split_whitespace()
        .map(|word| word.trim_matches(|c: char| c.is_ascii_punctuation() && c != '-'))
        .any(|id| id.starts_with("pstack/") && !RULES.iter().any(|rule| rule.id == id))
}

// Only the first line of the approved goal can select a practice. Ignore source and answers.
pub(super) fn choose(goal: &str, en: bool) -> Option<Practice> {
    let title = goal.lines().next()?.to_lowercase();
    if unsupported(&title) {
        let reason = if en {
            "unavailable workflow"
        } else {
            "fluxo indisponível"
        };
        println!("pstack=unsupported automatic=none reason={reason}");
        return None;
    }
    let words = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let padded = format!(" {words} ");
    let mut matches = RULES
        .iter()
        .filter(|rule| rule.phrases().any(|s| padded.contains(&format!(" {s} "))));
    let rule = matches.next()?;
    if matches.next().is_some() || rule.uncertain(&title, &words) {
        let reason = if en {
            "unclear request"
        } else {
            "pedido ambíguo"
        };
        println!("pstack=ambiguous automatic=none reason={reason}");
        return None;
    }
    rule.select(en)
}

impl Rule {
    fn phrases(&self) -> impl Iterator<Item = &str> {
        [self.en, self.pt]
            .into_iter()
            .chain(self.aliases.iter().copied())
    }

    fn uncertain(&self, title: &str, words: &str) -> bool {
        const DOUBT: &[&str] = &[
            "maybe", "perhaps", "not", "never", "without", "avoid", "talvez", "não", "sem",
            "evitar",
        ];
        // An exact label separates the request from data such as "valores não nulos".
        let labelled = title
            .split_once(':')
            .is_some_and(|(head, _)| self.phrases().any(|s| s == head.trim()));
        title.contains('?')
            || (!labelled
                && (words.starts_with("no ")
                    || words.split_whitespace().any(|w| DOUBT.contains(&w))))
    }

    fn select(&self, en: bool) -> Option<Practice> {
        let reason = if en { self.en } else { self.pt };
        let id = self.id;
        match self.action {
            Action::Assign(roles) => Some(Practice { id, reason, roles }),
            Action::Suggest(calls) => {
                let needs = requirements(id)?;
                println!(
                    "workflow={id} status=advice_only requires={needs} sample_extra_calls={calls} extra_calls_started=0 cost=unknown reason={reason}"
                );
                None
            }
        }
    }
}
