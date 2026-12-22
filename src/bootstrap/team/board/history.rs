mod events;
pub(super) mod view;

use super::super::{
    board::task_key,
    evidence::{field, require},
    feedback::verify_plan,
    local_task,
    stages::{clock, reader::Record},
};
use events::Events;
pub(super) use events::timestamp;
use std::{
    cell::OnceCell,
    collections::{BTreeMap, BTreeSet},
    io,
    path::Path,
};

#[derive(Default)]
pub(super) struct Timeline {
    project: OnceCell<String>,
    entries: Vec<Entry>,
    gaps: BTreeSet<String>,
}

struct Entry {
    id: String,
    phase: &'static str,
    record: Record,
    events: Events,
    issue: Option<i32>,
    approval: Option<(String, String)>,
}

impl Entry {
    fn start(&self) -> (u64, u64) {
        self.events.stamps[0]
    }

    fn finish(&self) -> u64 {
        self.events.stamps.last().unwrap().0
    }

    fn produced(&self, phase: &str, digest: &str) -> bool {
        self.phase == phase && self.events.output.as_deref() == Some(digest)
    }

    fn check_task(&self, project: &str, text: &str, key: &str) -> io::Result<()> {
        let mut same = clock::task_id(key)? == self.events.task;
        if local_task::marked(text) {
            require(
                key != self.id && field(text, "project_sha256")? == project,
                "Tarefa local diferente",
            )?;
            // Older direct local runs recorded their attempt ID as the clock key.
            if !same && self.record.plan.is_none() {
                same = clock::task_id(&self.id)? == self.events.task;
            }
        }
        require(same, "Tarefa diferente")
    }

    fn bind(
        &mut self,
        root: &Path,
        project: &str,
        text: &str,
        project_view: bool,
    ) -> io::Result<()> {
        let (key, issue) = task_key(text, &self.id);
        self.check_task(project, text, &key)?;
        self.issue = issue;
        if project_view
            && let Some(plan) = &self.record.plan
            && verify_plan(root, plan, text).is_ok()
        {
            self.approval = Some((
                field(text, "plan_sha256")?.into(),
                field(text, "review_sha256")?.into(),
            ));
        }
        Ok(())
    }
}

impl Timeline {
    pub(super) fn gap(&mut self, dir: &str) {
        self.gaps.insert(dir.into());
    }

    pub(super) fn observe(
        &mut self,
        root: &Path,
        phase: &'static str,
        dir: &str,
        id: &str,
        record: Record,
        run: Option<(&str, bool)>,
    ) {
        let project = self
            .project
            .get_or_init(|| clock::project_id(root).unwrap_or_default());
        let Ok(events) = events::read(root, dir, project, phase, id, &record) else {
            self.gap(dir);
            return;
        };
        let mut entry = Entry {
            id: id.into(),
            phase,
            record,
            events,
            issue: None,
            approval: None,
        };
        if let Some((text, project_view)) = run
            && entry.bind(root, project, text, project_view).is_err()
        {
            self.gap(id);
            return;
        }
        if phase != "run"
            && entry.events.output.is_none()
            && entry.record.rows.iter().all(|row| row.outcome == "ok")
        {
            self.gap(dir);
        }
        self.entries.push(entry);
    }

    // Reject both owners of a collision, independently of directory listing order.
    pub(super) fn order(&mut self) -> BTreeMap<String, (u64, u64)> {
        let mut owners = BTreeMap::new();
        let mut duplicates = BTreeSet::new();
        let mut ids = BTreeSet::new();
        for entry in &self.entries {
            if !ids.insert(&entry.id) {
                duplicates.insert(entry.id.clone());
            }
            for &(seq, _) in &entry.events.stamps {
                if let Some(other) = owners.insert(seq, &entry.id) {
                    duplicates.extend([other.clone(), entry.id.clone()]);
                }
            }
        }
        self.entries.retain(|entry| {
            if duplicates.contains(&entry.id) {
                self.gaps
                    .insert(events::directory(entry.phase, &entry.id, &entry.record).into());
                return false;
            }
            true
        });
        self.entries.sort_unstable_by_key(Entry::start);
        self.entries
            .iter()
            .filter(|e| e.phase == "run")
            .map(|e| (e.id.clone(), e.start()))
            .collect()
    }

    fn selected(&self, run: &Entry) -> Option<&str> {
        let parent = run.record.plan.as_deref()?;
        let (plan_hash, review) = run.approval.as_ref()?;
        if self.gaps.contains(parent) {
            return None;
        }
        let same_task = |e: &&Entry| {
            e.events.task == run.events.task && e.record.plan.as_deref() == Some(parent)
        };
        let plan = self
            .entries
            .iter()
            .filter(same_task)
            .find(|e| e.produced("plan", plan_hash))?;
        let mut matching = self.entries.iter().filter(same_task).filter(|e| {
            e.produced("qa", review) && plan.finish() < e.start().0 && e.finish() < run.start().0
        });
        let qa = matching.next()?;
        matching.next().is_none().then_some(&qa.id)
    }
}
