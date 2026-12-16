use std::{collections::BTreeMap, os::unix::fs::MetadataExt, path::Path};

pub(super) struct Entry {
    pub issue: i32,
    pub title: Option<String>,
}

fn title(text: &str) -> Option<String> {
    let text = text.trim_matches(' ');
    let safe = |ch: char| ch.is_alphanumeric() || " .,!?:_-+()/%'&\"…–—#[]".contains(ch);
    ((1..=80).contains(&text.chars().count()) && text.chars().all(safe)).then(|| text.to_owned())
}

fn entries(rows: std::str::Lines<'_>) -> BTreeMap<String, Entry> {
    let mut queue = BTreeMap::new();
    for row in rows {
        let mut fields = row.splitn(3, '\t');
        let Some((repo, number)) = fields.next().zip(fields.next()) else {
            continue;
        };
        let Some((key, issue)) = super::report::issue_key(repo, number) else {
            continue;
        };
        // Conflicting names must never be resolved by the order of the rows.
        queue
            .entry(key)
            .and_modify(|e: &mut Entry| e.title = None)
            .or_insert_with(|| Entry {
                issue,
                title: fields.next().and_then(title),
            });
    }
    queue
}

pub(super) fn read(root: &Path) -> Option<BTreeMap<String, Entry>> {
    let text = super::private_record(root, "queue.tsv", "Invalid queue").ok()?;
    let mut rows = text.lines();
    let project = root.symlink_metadata().ok()?;
    let header = format!("v1\t{}:{}", project.dev(), project.ino());
    if rows.next()? != header {
        return None;
    }
    Some(entries(rows))
}
