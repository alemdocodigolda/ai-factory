use super::*;
use crate::bootstrap::team::board::view::Label;

pub(in crate::bootstrap::team::board) struct Comparison {
    verified: Option<(Change, Report)>,
}

pub(super) type Pair = (usize, [Side; 2]);

pub(super) struct Side {
    run: String,
    qa: String,
    finding: &'static str,
    quality: &'static str,
    measures: Option<(f64, f64)>,
    elapsed: u128,
    cost: Option<String>,
}

fn cost(row: &Row<'_>) -> Option<String> {
    let (currency, a) = whole(&row.qa.costs)?;
    let (other, b) = whole(&row.run.costs)?;
    (currency == other).then(|| format!("{} {currency}", amount(a + b)))
}

impl Side {
    pub(super) fn capture(row: &Row<'_>) -> Self {
        Self {
            run: row.run.id.into(),
            qa: row.qa.id.into(),
            finding: match row.finding {
                Finding::Repeat(_) => "repeat",
                Finding::Clean(_) => "clean",
                Finding::Missing => "missing",
            },
            quality: row.check.quality,
            measures: row.check.metrics.as_ref().map(|m| (m.coverage, m.crap)),
            elapsed: row.run.elapsed + row.qa.elapsed,
            cost: cost(row),
        }
    }

    fn outcome(&self, t: Label) -> &'static str {
        match self.finding {
            "repeat" => t("Repetiu-se", "Recurred"),
            "clean" => t("Sem repetição verificada", "Checked without recurrence"),
            _ => t("Verificação em falta", "Missing check"),
        }
    }

    fn quality(&self, t: Label) -> String {
        let label = match self.quality {
            "passed" => t("Aprovada", "Passed"),
            "failed" => t("Falhou", "Failed"),
            "review" => t("Rever", "Review"),
            "unsupported" => t("Sem suporte", "Unsupported"),
            _ => t("Indisponível", "Unavailable"),
        };
        match &self.measures {
            Some((coverage, crap)) => format!(
                "{label} · {} {coverage}% · CRAP {crap}",
                t("cobertura", "coverage")
            ),
            None => label.into(),
        }
    }

    fn row(
        &self,
        label: &str,
        issues: &BTreeMap<&str, Option<i32>>,
        linked: bool,
        t: Label,
    ) -> String {
        let run = &self.run;
        let qa = &self.qa;
        let issue = issues[run.as_str()]
            .map(|n| format!("#{n} · "))
            .unwrap_or_default();
        let link = if linked {
            format!(
                r#"<button aria-haspopup="dialog" aria-controls="stage-{qa}-qa">QA · {qa} ↗</button>"#
            )
        } else {
            format!(
                "<code>QA · {qa} · {}</code>",
                t("Etapa por verificar", "Stage unverified")
            )
        };
        let price = self
            .cost
            .as_deref()
            .unwrap_or(t("Custo indisponível", "Cost unavailable"));
        format!(
            r#"<li><b>{label} · {}</b>{link}<button aria-haspopup="dialog" aria-controls="attempt-{run}">{issue}{run} ↗</button><span>{} · {} · {} ms · {price}</span></li>"#,
            self.outcome(t),
            t("Qualidade", "Quality"),
            self.quality(t),
            self.elapsed
        )
    }
}

impl Count {
    fn panel(&self, title: &str, version: &str, t: Label) -> String {
        let checked = self.checked();
        let rate = if checked == 0 {
            "—".into()
        } else {
            format!("{}/{checked}", self.affected)
        };
        format!(
            "<li><b>{title} · {rate}</b><code>{}</code><span>{} {} · {} {checked} · {} {} · {} {}</span></li>",
            &version[..12],
            t("Afetadas", "Affected"),
            self.affected,
            t("Verificadas", "Checked"),
            t("Elegíveis", "Eligible"),
            self.eligible,
            t("Em falta", "Missing"),
            self.missing
        )
    }
}

impl Report {
    fn change(&self, t: Label) -> String {
        if self.status() != "observed" {
            return format!(
                "{} · {} {}",
                t("Inconclusivo", "Inconclusive"),
                t("Pares excluídos", "Excluded pairs"),
                self.excluded
            );
        }
        let delta = self.after.affected as i64 - self.before.affected as i64;
        let status = match delta.cmp(&0) {
            std::cmp::Ordering::Less => t("Menos recorrências", "Fewer recurrences"),
            std::cmp::Ordering::Equal => t("Taxa inalterada", "Unchanged rate"),
            std::cmp::Ordering::Greater => t("Mais recorrências", "More recurrences"),
        };
        format!("{status} · {delta:+}")
    }
}

impl Comparison {
    pub(in crate::bootstrap::team::board) fn read(root: &Path) -> Option<Self> {
        let dir = root.join(".factory");
        let revision = dir.join("revision.tsv");
        let pairs = dir.join("pairs.tsv");
        if [&revision, &pairs].iter().all(|p| {
            p.symlink_metadata()
                .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
        }) {
            return None;
        }
        let verified = Change::read(root, &revision).and_then(|change| {
            let text = private(&pairs)?;
            Ok(Self::collect(root, change, &text))
        });
        Some(verified.unwrap_or(Self { verified: None }))
    }

    pub(super) fn collect(root: &Path, change: Change, text: &str) -> Self {
        let mut report = Report {
            pairs: Some(Vec::new()),
            ..Report::default()
        };
        report.collect(root, &change, text);
        Self {
            verified: Some((change, report)),
        }
    }

    pub(in crate::bootstrap::team::board) fn html(
        &self,
        issues: &BTreeMap<&str, Option<i32>>,
        linked: impl Fn(&str, &str) -> bool,
        category: fn(&str, Label) -> &'static str,
        t: Label,
    ) -> String {
        let title = t("Seguimento da orientação de QA", "QA guidance follow-up");
        let unavailable = || {
            format!(
                r#"<section data-follow-up="inconclusive"><h3>{title}</h3><p>{}</p></section>"#,
                t(
                    "Inconclusivo · Verifica a revisão e os pares locais.",
                    "Inconclusive · Check the revision and the local pairs."
                )
            )
        };
        let Some((c, r)) = &self.verified else {
            return unavailable();
        };
        let before = t("Anterior", "Before");
        let after = t("Revista", "Revised");
        let mut details = String::new();
        for (number, pair) in r.pairs.iter().flatten() {
            if pair
                .iter()
                .any(|side| !issues.contains_key(side.run.as_str()))
            {
                return unavailable();
            }
            let [a, b] = pair;
            details += &format!(
                r#"<details data-pair><summary>{} {}</summary><ol>{}{}</ol></details>"#,
                t("Par", "Pair"),
                number,
                a.row(before, issues, linked(&a.run, &a.qa), t),
                b.row(after, issues, linked(&b.run, &b.qa), t)
            );
        }
        let (criterion, kind) = c.problem.labels();
        let version = c.version;
        let remaining = if r.after.affected > 0 {
            t(
                " · Há recorrências a rever.",
                " · Recurrences require review.",
            )
        } else {
            ""
        };
        format!(
            r#"<section data-follow-up="{}"><h3>{title}</h3><p>{} · {criterion} · {} · {}@{version}</p><ol>{}{}</ol><p><b>{}</b> · {} {}{remaining}</p><p>{}</p>{details}</section>"#,
            r.status(),
            t("Orientação de QA revista para", "QA guidance revised for"),
            category(kind, t),
            c.target,
            r.before.panel(before, &c.original, t),
            r.after.panel(after, &c.proposed, t),
            r.change(t),
            t("Usos confirmados", "Confirmed uses"),
            r.after.eligible,
            t(
                "Trabalho do projeto. Os ensaios ficam de fora. O tempo e o custo somam QA e execução. A diferença observada não prova a causa.",
                "Project work only. Trials are excluded. Time and cost include QA and execution. An observed difference does not establish cause."
            )
        )
    }
}

#[test]
fn follow_up_dashboard_does_not_infer_cost_quality_or_a_link_to_qa() {
    let dir = crate::bootstrap::process::Temp::new().unwrap();
    let root = &dir.path;
    let c = super::tests::original(root);
    let pair = super::tests::simulated(root, 0, false, "repeat");
    let (a, b) = pair.split_once('\t').unwrap();
    let data = [a, b].map(|key| selection::record(root, key).unwrap());
    let mut row = Row::read(root, &c, [a, b], &data).unwrap();
    let issues = BTreeMap::from([(row.run.id, None)]);
    row.qa.costs.units = BTreeMap::from([("EUR".into(), (200_000, 1))]);
    row.check.metrics = None;
    for (quality, label) in [
        ("failed", "Failed"),
        ("review", "Review"),
        ("unsupported", "Unsupported"),
        ("unavailable", "Unavailable"),
    ] {
        row.check.quality = quality;
        let html = Side::capture(&row).row("Before", &issues, false, |_, en| en);
        assert!(html.contains(&format!("Quality · {label} · 127 ms · Cost unavailable")));
        assert!(html.contains("Stage unverified") && !html.contains("stage-factory.Q"));
        assert!(!html.contains("CRAP") && !html.contains("coverage"));
    }
    row.qa.costs.units.clear();
    assert!(cost(&row).is_none());
}
