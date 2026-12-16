use super::{
    super::evidence::{read_local, require, run_dir},
    decision::{proof, write_once},
    history::timestamp,
    inbox::{Gate, Kind},
    queue,
    report::issue_key,
    view::Label,
};
use std::{io, path::Path};

const FILE: &str = "answer.tsv";
const CHOICES: [&str; 2] = ["answer-a", "answer-b"];

pub(super) struct Question<'a> {
    pub key: String,
    pub id: &'a str,
    pub version: &'a str,
    row: &'a str,
    ready: Option<u64>,
    text: String,
    labels: Option<[String; 2]>,
}

fn reviewed_options(options: &[&str]) -> Option<[String; 2]> {
    let [a, b] = options else { return None };
    let (a, b) = (queue::title(a)?, queue::title(b)?);
    (a != b).then_some([a, b])
}

impl<'a> Question<'a> {
    pub fn parse(row: &'a str) -> Option<Self> {
        let fields = row.split('\t').collect::<Vec<_>>();
        let [repo, number, id, version, date, text, options @ ..] = fields.as_slice() else {
            return None;
        };
        let (key, _) = issue_key(repo, number)?;
        let ready = if *date == "-" {
            None
        } else {
            Some(timestamp(date)?)
        };
        let labels = if options.is_empty() {
            None
        } else {
            Some(reviewed_options(options)?)
        };
        Some(Self {
            key,
            id,
            version,
            row,
            ready,
            text: queue::title(text)?,
            labels,
        })
    }

    pub fn apply(self, root: &Path, gate: &mut Gate) {
        if let Some(answer) = recorded(root, self.id, self.version)
            && answer.row == self.row
        {
            return;
        }
        let options = self
            .labels
            .and_then(|labels| Options::new(root, self.id, self.row, labels));
        gate.ready = self.ready;
        gate.kind = Kind::Question(self.text, options.map(Box::new));
    }
}

pub(super) struct Options {
    row: String,
    labels: [String; 2],
    proofs: [String; 2],
}

impl Options {
    fn new(root: &Path, id: &str, row: &str, labels: [String; 2]) -> Option<Self> {
        let path = run_dir(root, id).ok()?.join(FILE);
        if !path
            .symlink_metadata()
            .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
        {
            return None;
        }
        let [a, b] = CHOICES.map(|choice| proof(root, id, choice, row).ok());
        Some(Self {
            row: row.into(),
            labels,
            proofs: [a?, b?],
        })
    }

    pub(super) fn detail(&self, id: &str, t: Label) -> String {
        let mut html = format!(
            r#"<div class="decision"><p>{}</p>"#,
            t(
                "A resposta fica neste plano. Revê o âmbito antes de a usar. Não há envio automático.",
                "The answer stays with this plan. Review scope before using it. Nothing is sent automatically."
            )
        );
        for (i, choice) in CHOICES.iter().enumerate() {
            html += &format!(
                r#"<details hidden data-review="{id} {choice} {}"><summary>{}</summary></details>"#,
                self.proofs[i],
                self.labels[i].replace('&', "&amp;")
            );
        }
        html + "</div>"
    }

    pub(super) fn save(&self, root: &Path, id: &str, choice: &str, token: &str) -> io::Result<()> {
        require(
            CHOICES
                .iter()
                .zip(&self.proofs)
                .any(|(c, p)| *c == choice && p == token),
            "Resposta inválida",
        )?;
        let path = run_dir(root, id)?.join(FILE);
        write_once(&path, &format!("v1\t{choice}\t{token}\t{}\n", self.row))
    }
}

pub(super) struct Answer {
    row: String,
    question: String,
    label: String,
}

// Read only the choice bound to this plan and the complete reviewed question.
pub(super) fn recorded(root: &Path, id: &str, version: &str) -> Option<Answer> {
    let (line, _) = read_local(root, id, FILE).ok()?;
    let mut fields = line.strip_suffix('\n')?.splitn(4, '\t');
    if fields.next()? != "v1" {
        return None;
    }
    let (choice, token, row) = (fields.next()?, fields.next()?, fields.next()?);
    Answer::verify(root, id, version, choice, token, row)
}

impl Answer {
    pub(super) fn detail(&self, t: Label) -> String {
        format!(
            "<p><b>{}</b> · {} · {}</p>",
            t("Resposta local · Kanban", "Local answer · Kanban"),
            self.question.replace('&', "&amp;"),
            self.label.replace('&', "&amp;")
        )
    }

    fn verify(
        root: &Path,
        id: &str,
        version: &str,
        choice: &str,
        token: &str,
        row: &str,
    ) -> Option<Self> {
        let i = CHOICES.iter().position(|c| *c == choice)?;
        let q = Question::parse(row)?;
        if (q.id, q.version) != (id, version) || proof(root, id, choice, row).ok()? != token {
            return None;
        }
        Some(Answer {
            row: row.into(),
            question: q.text,
            label: q.labels?[i].clone(),
        })
    }
}
