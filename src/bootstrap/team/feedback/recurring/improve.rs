use super::{Evidence, Group, Groups, Note, Trace, View, field, header, inspect, require, sha256};
use crate::bootstrap::team::scope;
use std::{cmp::Reverse, io, path::Path, process::ExitCode, time::SystemTime};

pub(super) fn screen(text: &str, trace: Option<&Trace>, notes: &mut Vec<Note>) -> io::Result<()> {
    require(
        trace.is_some() || field(text, "state")? != "failed",
        "Falha sem registo de etapas válido",
    )?;
    // Keep stop codes for independent verification against the trace.
    notes.retain(|n| n.differs || n.code.is_some() || n.labels.category == "useful_result");
    Ok(())
}

fn instruction(group: &Group) -> (&'static str, &'static str) {
    match (group.reason, group.category.as_str(), group.stage) {
        ("timeout", _, _) => (
            "Check the duration of the slowest step against its time limit before retrying.",
            "Compara a duração da etapa mais lenta com o respetivo limite antes de tentar novamente.",
        ),
        ("provider_unavailable", _, _) => (
            "Check that the configured client is installed and accessible before retrying.",
            "Confirma se o cliente configurado está instalado e acessível antes de tentar novamente.",
        ),
        ("invalid_response", _, _) => (
            "Compare the response with the required format and identify the first invalid field.",
            "Compara a resposta com o formato exigido e identifica o primeiro campo inválido.",
        ),
        ("checks_failed", _, _) => (
            "Reproduce the first failing check on the baseline and compare it with the candidate.",
            "Reproduz a primeira verificação que falhou na versão de base e compara o resultado com o da versão proposta.",
        ),
        (_, "unnecessary_step", _) => (
            "Identify which requirement each step verifies and remove only redundant steps while preserving mandatory checks.",
            "Identifica o requisito que cada etapa verifica e remove apenas as etapas redundantes, mantendo as verificações obrigatórias.",
        ),
        (_, "missed_requirement", "qa") => (
            "Write a test that fails when the required behavior is missing and passes when it is present.",
            "Escreve um teste que falhe quando faltar o comportamento exigido e passe quando esse comportamento estiver presente.",
        ),
        _ => (
            "Trace the required behavior to a concrete check and identify any missing evidence before accepting the result.",
            "Associa o comportamento exigido a uma verificação concreta e identifica as provas em falta antes de aceitar o resultado.",
        ),
    }
}

fn proposal(group: &Group) -> io::Result<String> {
    let mut text = instruction(group).0.to_owned();
    if group.criterion != "-" {
        text[..1].make_ascii_lowercase();
        text = format!("For {}, {text}", group.criterion);
    }
    scope::project_guidance(&text)?;
    Ok(text)
}

fn action(group: &Group) -> &'static str {
    if group.stage == "qa" && group.criterion != "-" && group.reason == "-" {
        "qa_guidance"
    } else {
        "manual_review"
    }
}

pub(in crate::bootstrap::team) struct Suggestion {
    pub profile: String,
    pub stage: &'static str,
    pub criterion: String,
    pub action: &'static str,
    pub tasks: usize,
    pub attempts: usize,
    pub instruction: &'static str,
    pub instruction_pt: &'static str,
}

#[derive(Default)]
pub(in crate::bootstrap::team) struct Suggestions {
    groups: Groups,
    recurring: Groups,
    unresolved: Vec<String>,
}

impl Suggestions {
    pub(in crate::bootstrap::team) fn observe(
        &mut self,
        root: &Path,
        run: &str,
        text: &str,
        modified: SystemTime,
    ) {
        if inspect(
            root,
            run,
            text,
            modified,
            &mut self.groups,
            View::Board(&mut self.recurring),
        )
        .is_err()
        {
            self.unresolved.push(format!("unresolved run={run}"));
        }
    }

    pub(in crate::bootstrap::team) fn recurring(
        &self,
    ) -> impl Iterator<Item = (&Group, usize, &std::collections::BTreeSet<String>)> {
        self.recurring
            .iter()
            .map(|(group, evidence)| (group, evidence.tasks.len(), &evidence.attempts))
    }

    pub(in crate::bootstrap::team) fn finish(mut self) -> (Vec<Suggestion>, usize) {
        let items = ranked(self.groups, &mut self.unresolved)
            .into_iter()
            .map(|(group, evidence)| {
                let (instruction, instruction_pt) = instruction(&group);
                Suggestion {
                    action: action(&group),
                    profile: group.profile,
                    stage: group.stage,
                    criterion: group.criterion,
                    tasks: evidence.tasks.len(),
                    attempts: evidence.attempts.len(),
                    instruction,
                    instruction_pt,
                }
            })
            .collect();
        (items, self.unresolved.len())
    }
}

fn ranked(groups: Groups, unresolved: &mut Vec<String>) -> Vec<(Group, Evidence)> {
    for (group, evidence) in &groups {
        if group.kind == "unresolved" {
            unresolved.extend(
                evidence
                    .attempts
                    .iter()
                    .map(|run| format!("unresolved run={run}")),
            );
        }
    }
    unresolved.sort_unstable();
    unresolved.dedup();
    let mut candidates: Vec<_> = groups
        .into_iter()
        .filter(|(g, e)| g.kind == "problem" && e.tasks.len() >= 2)
        .collect();
    // Stable sort preserves the existing group order for equal counts.
    candidates.sort_by_key(|(_, e)| Reverse((e.tasks.len(), e.attempts.len())));
    candidates
}

pub(super) fn report(
    groups: Groups,
    mut unresolved: Vec<String>,
) -> io::Result<(String, ExitCode)> {
    let candidates = ranked(groups, &mut unresolved);
    let (state, code) = match (!unresolved.is_empty(), candidates.is_empty()) {
        (true, _) => ("incomplete", ExitCode::FAILURE),
        (_, true) => ("none", ExitCode::SUCCESS),
        _ => ("ready", ExitCode::SUCCESS),
    };
    let mut rows = vec![format!("improve={state} candidates={}", candidates.len())];
    for (index, (group, evidence)) in candidates.into_iter().enumerate() {
        let text = proposal(&group)?;
        rows.push(format!(
            "priority={} action={} {}",
            index + 1,
            action(&group),
            header(&group, &evidence)
        ));
        rows.push(format!("proposed={text}"));
        rows.push(format!("proposed_sha256={}", sha256(text.as_bytes())?));
        rows.extend(evidence.references);
    }
    rows.extend(unresolved);
    Ok((rows.join("\n"), code))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bootstrap::process::Temp;
    use std::fs;

    #[test]
    fn board_counts_a_busy_log_once_and_recovers_on_refresh() {
        let root = Temp::new().unwrap();
        let run = "factory.Example123";
        let dir = root.path.join(".factory").join(run);
        fs::create_dir_all(&dir).unwrap();
        let text = format!(
            "profile=Node\nbase_sha256={}\nstate=review_required\n",
            "a".repeat(64)
        );
        fs::write(dir.join("report.txt"), &text).unwrap();
        let file = super::super::super::journal(&dir.join("feedback.tsv"), true).unwrap();
        let refresh = || {
            let mut suggestions = Suggestions::default();
            for _ in 0..2 {
                suggestions.observe(&root.path, run, &text, SystemTime::now());
            }
            let (items, unresolved) = suggestions.finish();
            assert!(items.is_empty());
            unresolved
        };
        file.lock().unwrap();
        assert_eq!(refresh(), 1);
        drop(file);
        assert_eq!(refresh(), 0);
    }
}
