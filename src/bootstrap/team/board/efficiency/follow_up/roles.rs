use super::*;
use crate::bootstrap::team::{
    board::{
        history::{Timeline, timestamp},
        project_record, task_key,
        view::{Label, role as role_name},
    },
    eligibility,
    evidence::valid_digest,
    feedback,
};

#[derive(Default)]
pub(in crate::bootstrap::team::board) struct RolePairs(BTreeMap<String, Reviews>);

#[derive(Default)]
struct Reviews {
    seen: BTreeSet<String>,
    cases: BTreeMap<Selection, Case>,
    invalid: bool,
}

#[derive(Eq, Ord, PartialEq, PartialOrd)]
struct Selection {
    case: String,
    criterion: String,
    category: String,
    versions: [String; 2],
}

#[derive(Default)]
struct Case {
    counts: Report,
    pairs: Vec<[Use; 2]>,
}

struct Use {
    id: String,
    issue: i32,
    start: u64,
    end: u64,
    result: Finding,
}

fn assessed(id: &str, used: u64, now: u64, when: &str, state: &str) -> Option<Finding> {
    if (when, state) == ("-", "unknown") {
        return Some(Finding::Missing);
    }
    if !(used..=now).contains(&timestamp(when)?) {
        return None;
    }
    match state {
        "repeat" => Some(Finding::Repeat(id.into())),
        "clean" => Some(Finding::Clean(id.into())),
        _ => None,
    }
}

fn role_input<'a>(s: &'a Sample<'_>, role: &str) -> Option<&'a str> {
    match eligibility::scope(s.stage, role)? {
        "diff" => {
            delivery::security_evidence(&s.output).ok()?;
            digest(&s.output, "patch_sha256").ok()
        }
        "paths" => field(&s.output, "criterion").ok(),
        "goal" | "source" => digest(&s.output, "goal_sha256").ok(),
        _ => None,
    }
}

fn matched(a: &Sample<'_>, b: &Sample<'_>, role: &str) -> bool {
    compatible(a, b)
        && role_input(a, role).is_some_and(|input| role_input(b, role) == Some(input))
        && a.team.len() == b.team.len()
        && a.team.iter().zip(&b.team).all(|(x, y)| {
            if x.role == role {
                x.same_worker(y)
            } else {
                x == y
            }
        })
}

struct Reader<'a> {
    root: &'a Path,
    history: &'a Timeline,
    now: u64,
}

impl Reader<'_> {
    fn confirmed(&self, s: &Sample<'_>, role: &str, data: &[&str]) -> Option<Use> {
        let [version, used, when, state] = data else {
            return None;
        };
        let agent = s.team.iter().take(s.costs.calls).find(|a| a.role == role)?;
        if agent.guidance != *version {
            return None;
        }
        let (start, end, ms) = self.history.completed_stage(s.id, role)?;
        let used = timestamp(used).filter(|date| (ms..=self.now).contains(date))?;
        Some(Use {
            id: s.id.into(),
            issue: task_key(&s.output, s.id).1?,
            start,
            end,
            result: assessed(s.id, used, self.now, when, state)?,
        })
    }

    fn pair(&self, role: &str, fields: &[&str]) -> Option<[Use; 2]> {
        let left = selection::record(self.root, fields[0]).ok()?;
        let right = selection::record(self.root, fields[5]).ok()?;
        let a = selection::read(self.root, fields[0], &left).ok()?;
        let b = selection::read(self.root, fields[5], &right).ok()?;
        if !matched(&a, &b, role) || task_key(&a.output, a.id) != task_key(&b.output, b.id) {
            return None;
        }
        let x = self.confirmed(&a, role, &fields[1..5])?;
        let y = self.confirmed(&b, role, &fields[6..])?;
        (x.end < y.start).then_some([x, y])
    }
}

impl Selection {
    fn read(fields: &[&str]) -> Option<Self> {
        let [
            "reviewed",
            _,
            case,
            criterion,
            category,
            a,
            v1,
            _,
            _,
            _,
            b,
            v2,
            _,
            _,
            _,
        ] = fields
        else {
            return None;
        };
        if !valid_digest(case)
            || !feedback::valid("criterion", criterion)
            || !feedback::valid("category", category)
            || *category == "useful_result"
            || v1.eq_ignore_ascii_case(v2)
            || a == b
        {
            return None;
        }
        Some(Self {
            case: case.to_ascii_lowercase(),
            criterion: (*criterion).into(),
            category: (*category).into(),
            versions: [(*v1).into(), (*v2).into()],
        })
    }
}

impl Reviews {
    fn add(&mut self, reader: &Reader<'_>, fields: &[&str]) -> Option<()> {
        let selected = Selection::read(fields)?;
        let pair = reader.pair(fields[1], &fields[5..])?;
        if !pair.iter().all(|side| self.seen.insert(side.id.clone())) {
            return None;
        }
        let case = self.cases.entry(selected).or_default();
        case.counts.before.add(&pair[0].result);
        case.counts.after.add(&pair[1].result);
        case.pairs.push(pair);
        Some(())
    }
}

impl Use {
    fn link(&self, role: &str, side: &str, t: Label) -> String {
        let result = dashboard::outcome(result(&self.result).0, t);
        let id = &self.id;
        let name = role_name(role, t);
        format!(
            r#"<li><button aria-haspopup="dialog" aria-controls="stage-{id}-{role}">{side} · #{} · {name} · {id} ↗</button>{result}</li>"#,
            self.issue
        )
    }
}

type Category = fn(&str, Label) -> &'static str;

impl Case {
    fn summary(&self, t: Label) -> String {
        let a = &self.counts.before;
        let b = &self.counts.after;
        if a.checked() == 0 || b.checked() == 0 {
            return t("Indisponível", "Unavailable").into();
        }
        if self.counts.status() == "observed" {
            return self.counts.change(t);
        }
        format!(
            "{} · {}/{} → {}/{}",
            t(
                "Parcial · Resultados confirmados",
                "Partial · Confirmed outcomes"
            ),
            a.checked(),
            a.eligible,
            b.checked(),
            b.eligible
        )
    }

    fn html(&self, id: &str, s: &Selection, category: Category, t: Label) -> String {
        let before = t("Anterior", "Before");
        let after = t("Revista", "Revised");
        let mut rows = String::new();
        for [a, b] in &self.pairs {
            rows += &a.link(id, before, t);
            rows += &b.link(id, after, t);
        }
        format!(
            r#"<div><p>{} · {} · {} · {}</p><ol>{}{}</ol><p><b>{}</b></p><details><summary>{}</summary><ul>{rows}</ul></details></div>"#,
            t("Caso", "Case"),
            &s.case[..12],
            s.criterion,
            category(&s.category, t),
            self.counts.before.panel(before, &s.versions[0], t),
            self.counts.after.panel(after, &s.versions[1], t),
            self.summary(t),
            t("Ver etapas em Produção", "View stages in Production")
        )
    }
}

impl RolePairs {
    pub(in crate::bootstrap::team::board) fn read(root: &Path, history: &Timeline) -> Self {
        let mut data = Self::default();
        let Some(now) = crate::bootstrap::utc_ms() else {
            return data;
        };
        let reader = Reader { root, history, now };
        let rows = project_record(root, "role-pairs.tsv").unwrap_or_default();
        for line in rows.lines() {
            let fields = line.split('\t').collect::<Vec<_>>();
            let Some(&id) = fields.get(1) else { continue };
            if id == "qa" || !feedback::valid("role", id) {
                continue;
            }
            let reviews = data.0.entry(id.into()).or_default();
            if reviews.add(&reader, &fields).is_none() {
                reviews.invalid = true;
            }
        }
        data
    }

    pub(in crate::bootstrap::team::board) fn html(&self, category: Category, t: Label) -> String {
        let mut out = format!(
            "<h3>{}</h3><p>{}</p>",
            t("Recorrências por papel", "Recurrences by role"),
            t(
                "Confirmação humana de utilização e resultado. O seguimento automático de QA é separado.",
                "An operator confirms use and outcome. Automated QA follow-up is separate."
            )
        );
        for id in ROLES.iter().map(|r| r.id).filter(|&id| id != "qa") {
            let name = role_name(id, t);
            let body = match self.0.get(id) {
                Some(review) if !review.invalid => {
                    let cases: String = review
                        .cases
                        .iter()
                        .map(|(s, c)| c.html(id, s, category, t))
                        .collect();
                    format!(
                        "<h4>{name} · {}</h4>{cases}",
                        t("Confirmação humana", "Operator-confirmed")
                    )
                }
                Some(_) => format!(
                    "<b>{name}</b> · {}",
                    t(
                        "Indisponível · Confirma os pares locais.",
                        "Unavailable · Check the local pairs."
                    )
                ),
                None => format!("<b>{name}</b> · {}", t("Indisponível", "Unavailable")),
            };
            out += &format!(r#"<section data-role-pairs="{id}">{body}</section>"#);
        }
        out
    }
}

#[test]
fn role_pairs_ignore_qa_and_unknown_roles_before_loading_attempts() {
    use crate::bootstrap::process::Temp;
    use std::{
        fs,
        os::unix::fs::{MetadataExt, PermissionsExt},
    };

    let temp = Temp::new().unwrap();
    let dir = temp.path.join(".factory");
    fs::create_dir(&dir).unwrap();
    let project = temp.path.metadata().unwrap();
    let file = dir.join("role-pairs.tsv");
    let rows = "reviewed\tqa\nreviewed\tunknown\nreviewed\tproduct\n";
    fs::write(
        &file,
        format!("v1\t{}:{}\n{rows}", project.dev(), project.ino()),
    )
    .unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();

    let data = RolePairs::read(&temp.path, &Timeline::default());
    assert_eq!(data.0.keys().collect::<Vec<_>>(), ["product"]);
    assert!(data.0["product"].invalid);
}
