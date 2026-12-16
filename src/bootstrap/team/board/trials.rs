use super::{
    history,
    metrics::table,
    view::{Label, role},
};
use crate::bootstrap::team::{
    project,
    replay::compare::panel::{self, Side, Study},
    stages::usage::amount,
};
use std::path::Path;

pub(super) type Selection = Result<Study, &'static str>;

fn manifest(root: &Path, name: &str, hash: &str) -> Result<String, &'static str> {
    let text = super::private_record(root, name, "manifest").map_err(|_| "manifest")?;
    if project::sha256(text.as_bytes()).as_deref().ok() != Some(hash) {
        return Err("manifest");
    }
    Ok(text)
}

fn selected(root: &Path) -> Selection {
    let selection = super::project_record(root, "trials.tsv").ok_or("selection")?;
    let fields = selection
        .strip_suffix('\n')
        .ok_or("selection")?
        .split('\t')
        .collect::<Vec<_>>();
    let [role, left, right] = fields.as_slice() else {
        return Err("selection");
    };
    let a = manifest(root, "trials-left.tsv", left)?;
    let b = manifest(root, "trials-right.tsv", right)?;
    panel::study(role, &a, &b)
}

pub(super) fn read(root: &Path) -> Option<Selection> {
    let dir = root.join(".factory");
    if !super::project_dir(&dir)
        || dir
            .join("trials.tsv")
            .symlink_metadata()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    {
        return None;
    }
    Some(selected(root))
}

fn costs(side: &Side, n: usize, t: Label) -> String {
    let known: usize = side.costs.values().map(|(_, k)| k).sum();
    if known < n {
        return format!("{} ({known}/{n})", t("Indisponível", "Unavailable"));
    }
    side.costs
        .iter()
        .map(|(unit, (sum, k))| format!("{} {unit} ({k}/{n})", amount(*sum)))
        .collect::<Vec<_>>()
        .join("<br>")
}

fn worker(side: &Side, n: usize, t: Label) -> String {
    let median = history::median(side.durations.clone());
    let model = side
        .model
        .unwrap_or(t("Modelo por confirmar", "Model unverified"));
    let price = costs(side, n, t);
    format!(
        "<tr><th>{}<br>{model}</th><td>{}/{n}</td><td>{median} ({}/{n})</td><td>{price}</td><td>{}</td></tr>",
        side.adapter,
        side.verified,
        side.durations.len(),
        side.unmatched
    )
}

fn changes(study: &Study, t: Label) -> String {
    let mut rows = String::new();
    for change in &study.changes {
        let verdict = match change.verdict {
            "gain" => t("Ganho", "Gain"),
            "regression" => t("Regressão", "Regression"),
            "unchanged" => t("Sem alteração", "Unchanged"),
            _ => t("Inconclusivo", "Inconclusive"),
        };
        rows += &format!(
            "<tr><th>{}</th><td>{}</td><td>{}</td><td>{verdict}</td></tr>",
            change.case, change.version, change.repetition
        );
    }
    table(
        &[
            t("Caso", "Case"),
            t("Versão", "Version"),
            t("Repetição", "Repetition"),
            t(
                "Da primeira para a segunda configuração",
                "First to second configuration",
            ),
        ],
        &rows,
    )
}

fn window(study: &Study, t: Label) -> String {
    match study.window {
        Some((a, b)) if history::timestamp(&b.to_string()).is_some() => {
            format!("{} – {}", history::view::utc(a), history::view::utc(b))
        }
        _ => t("Datas incompletas", "Incomplete dates").into(),
    }
}

fn results(study: &Study, t: Label) -> String {
    let n = study.changes.len();
    let workers = table(
        &[
            t("Cliente e modelo", "Client and model"),
            t("Sucessos verificados", "Verified successes"),
            t("Mediana", "Median"),
            t("Custo e cobertura", "Cost and coverage"),
            t("Sem par", "Unmatched"),
        ],
        &study
            .sides
            .iter()
            .map(|s| worker(s, n, t))
            .collect::<String>(),
    );
    let count = |verdict| {
        study
            .changes
            .iter()
            .filter(|c| c.verdict == verdict)
            .count()
    };
    let origin = if study.simulated {
        t("Simulação declarada", "Declared simulation")
    } else {
        t("Serviço real declarado", "Declared live service")
    };
    let size = if study.small {
        t("Amostra pequena", "Small sample")
    } else {
        t("Amostra descritiva", "Descriptive sample")
    };
    let caution = if study.role == "qa" {
        t(
            "<p>Verificação de QA incompleta. Gerar um teste exige revisão independente.</p>",
            "<p>Incomplete QA verification. Generated tests require independent review.</p>",
        )
    } else {
        ""
    };
    format!(
        r#"<h2>{} · {}</h2><p><strong>{origin} · {size}</strong></p>
        <p>{} · {}. {}</p>
        <p>{} · {n} · {} · {} · {} · {} · {} · {}</p>{caution}
        <div class="durations">{workers}</div>
        <div class="durations">{}</div><p>{}</p>"#,
        t("Ensaios comparáveis", "Matched trials"),
        role(&study.role, t),
        t("Período dos ensaios", "Trial window"),
        window(study, t),
        t(
            "Independente do período do projeto.",
            "Independent of the project period."
        ),
        t("Pares comparáveis", "Matched pairs"),
        t("Ganhos", "Gains"),
        count("gain"),
        t("Regressões", "Regressions"),
        count("regression"),
        t("Controlos excluídos", "Controls excluded"),
        study.controls,
        changes(study, t),
        t(
            "Os resultados dos ensaios ficam separados do projeto. Cada sucesso exige que o resultado e o processo passem na verificação.",
            "Trials are separate from project results. A verified success requires both outcome and process to pass."
        )
    )
}

pub(super) fn html(selected: Option<&Selection>, t: Label) -> String {
    let text = match selected {
        Some(Ok(study)) => results(study, t),
        Some(Err("unsupported")) => t("Papel sem ensaios suportados", "Unsupported trial role").into(),
        Some(Err("unmatched")) => t(
            "Sem pares de ensaios com entradas iguais.",
            "No matched trials with the same inputs.",
        ).into(),
        Some(Err(_)) => t(
            "Provas de ensaio indisponíveis. Verifica a seleção privada e os registos.",
            "Trial evidence unavailable. Check the private selection and records.",
        ).into(),
        None => t(
            "Sem ensaios selecionados. Para comparar, prepara a seleção privada em .factory/trials.tsv.",
            "No trials selected. To compare, prepare the private selection in .factory/trials.tsv.",
        ).into(),
    };
    format!(r#"<section class="period trials">{text}</section>"#)
}
