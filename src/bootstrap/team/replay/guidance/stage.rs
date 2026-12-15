use super::*;
#[cfg(test)]
mod tests;
use crate::bootstrap::team::{
    Member,
    evidence::bounded,
    preview::{Assignment, Job},
};
use approval::Review;
use history::History;
use std::io::Seek;

const INVALID: &str = "Orientação incompatível";

// Keep the journal locked from the final selection through dispatch.
pub(in crate::bootstrap::team) struct Lease {
    history: History,
    assignment: String,
}

pub(in crate::bootstrap::team) fn select(
    root: &Path,
    job: &mut Job<'_>,
    workers: &[Assignment],
    args: &[OsString],
) -> io::Result<Lease> {
    let [task, id, path, left, right] = args else {
        return Err(Error::other(INVALID));
    };
    let (Job::Qa(plan, _, members), [worker]) = (job, workers) else {
        return Err(Error::other(INVALID));
    };
    let [member] = members.as_mut_slice() else {
        return Err(Error::other(INVALID));
    };
    let review = Review::read(Path::new(path), Path::new(left), Path::new(right))?;
    review.check_task(task, plan.inputs.profile, &plan.selected)?;
    review.bind(root, id, worker, member)
}

impl Review {
    fn check_task(&self, task: &OsString, profile: Profile, files: &Files) -> io::Result<()> {
        let case = CASES
            .iter()
            .find(|c| c.id == self.plan.target)
            .ok_or(Error::other(INVALID))?;
        require(
            task == case.id && case.profile == format!("{profile:?}"),
            INVALID,
        )?;
        require(
            files.len() == 1 && files.contains_key(Path::new(case.scope)),
            INVALID,
        )
    }

    fn recipient(&self, worker: &Assignment, member: &Member) -> io::Result<()> {
        require(worker.role == "qa" && member.role.id == "qa", INVALID)?;
        require(
            worker.identity == self.worker && worker.model == Some(self.model),
            INVALID,
        )?;
        require(member.name == member.role.default_name(), INVALID)?;
        require(member.note() == field(&self.plan.text, "current")?, INVALID)
    }

    fn bind(
        &self,
        root: &Path,
        id: &OsString,
        worker: &Assignment,
        member: &mut Member,
    ) -> io::Result<Lease> {
        require(self.root == root.canonicalize()?, INVALID)?;
        let history = History::open(root, self.plan.target, false)?;
        let (active, proof) = history.active.as_ref().ok_or(Error::other(INVALID))?;
        require(id == active.as_str() && proof == &self.evidence, INVALID)?;
        self.recipient(worker, member)?;
        let note = self.plan.version("proposed")?.note;
        let assignment = format!(
            "qa\t{}\t{}\t{}\t{}\t{}\t{}",
            member.name,
            member.adapter.id,
            member.adapter.provider,
            self.model,
            self.worker,
            history.approved()?.guidance_sha256
        );
        println!(
            "{}guidance_approval_sha256={active}",
            self.preview(&history)?
        );
        member.guidance = note;
        Ok(Lease {
            history,
            assignment,
        })
    }
}

impl Usage {
    pub(super) fn verify(&self, text: &str, selection: &str) -> io::Result<()> {
        for (key, value) in [
            ("selection_sha256", selection),
            ("stage", "qa"),
            ("client_status", "returned"),
            ("model_verification", "verified"),
        ] {
            require(field(text, key)? == value, INVALID)?;
        }
        require(
            matches!(field(text, "state")?, "failed" | "complete"),
            INVALID,
        )?;
        let dispatch = field(text, "dispatch")?;
        self.route(
            dispatch,
            field(text, "assignment")?,
            field(text, "reported_model")?,
        )
    }
    fn route(&self, dispatch: &str, assignment: &str, model: &str) -> io::Result<()> {
        let (prefix, note) = assignment.rsplit_once('\t').ok_or(Error::other(INVALID))?;
        let (route, _) = prefix.rsplit_once('\t').ok_or(Error::other(INVALID))?;
        require(route == dispatch && note == self.guidance_sha256, INVALID)?;
        require(
            dispatch.starts_with("qa\t") && dispatch.split('\t').nth(4) == Some(model),
            INVALID,
        )
    }
}

impl Lease {
    pub(in crate::bootstrap::team) fn record(
        mut self,
        root: &Path,
        selection: &str,
        file: &mut File,
    ) -> io::Result<()> {
        file.rewind()?;
        let text = bounded(file, 65536)?;
        if field(&text, "model_verification").ok() != Some("verified") {
            return Ok(());
        }
        let approved = self.confirm(selection, &text)?;
        drop(self);
        require(usage(root, selection, &text)? == Some(approved), INVALID)
    }

    fn confirm(&mut self, selection: &str, text: &str) -> io::Result<Usage> {
        let approved = self.history.approved()?;
        approved.verify(text, selection)?;
        require(field(text, "assignment")? == self.assignment, INVALID)?;
        let digest = project::sha256(text.as_bytes())?;
        self.history.append(
            "use",
            &format!("{}\t{selection}\t{digest}", approved.approval_sha256),
        )?;
        Ok(approved)
    }
}
