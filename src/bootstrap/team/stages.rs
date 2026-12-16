pub(super) mod clock;
pub(super) mod reader;
pub mod skills;
pub(super) mod usage;
use super::{Member, evidence::validate_id, github::Issue, selection::Approval};
use crate::bootstrap::process::Temp;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Error, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::Instant,
};
pub(super) use usage::Call;

pub(super) struct Trace {
    file: File,
    usage: File,
    evaluation: bool,
    header: String,
    directory: PathBuf,
    calls: BTreeMap<&'static str, bool>,
    selection: Option<Approval>,
    clock: Option<clock::Clock>,
}

fn id(dir: &Path) -> io::Result<&str> {
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    validate_id(name)?;
    Ok(name)
}

impl Trace {
    pub(super) fn plan(root: &Path, dir: &Path, issue: &Issue) -> io::Result<Self> {
        let attempt = id(dir)?;
        let trace = Self::open(dir, "stages-v1.tsv", "plan", attempt, attempt)?;
        Ok(trace.for_issue(root, issue))
    }

    pub(super) fn qa(root: &Path, path: &Path, issue: &Issue) -> io::Result<Self> {
        let dir = path.parent().ok_or(Error::other("Plano inválido"))?;
        let temp = Temp::new()?;
        let attempt = id(&temp.path)?;
        let trace = Self::open(dir, &format!("qa-{attempt}.tsv"), "qa", attempt, id(dir)?)?;
        Ok(trace.for_issue(root, issue))
    }

    pub(super) fn run(dir: &Path, plan: Option<&str>) -> io::Result<Self> {
        if let Some(name) = plan {
            validate_id(name)?;
        }
        Self::open(dir, "stages-v1.tsv", "run", id(dir)?, plan.unwrap_or("-"))
    }

    pub(super) fn replay(dir: &Path) -> io::Result<Self> {
        Ok(Self {
            evaluation: true,
            ..Self::run(dir, None)?
        })
    }

    fn open(dir: &Path, name: &str, phase: &str, attempt: &str, plan: &str) -> io::Result<Self> {
        let header = format!("v1\t{phase}\t{attempt}\t{plan}");
        let create = |name: &str| -> io::Result<File> {
            let mut file = File::options()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(dir.join(name))?;
            writeln!(file, "{header}")?;
            Ok(file)
        };
        Ok(Self {
            evaluation: false,
            file: create(name)?,
            usage: create(&format!("usage-{attempt}.tsv"))?,
            header,
            directory: dir.to_owned(),
            calls: BTreeMap::new(),
            selection: None,
            clock: None,
        })
    }

    fn for_issue(self, root: &Path, issue: &Issue) -> Self {
        let key = format!("repository={}\nissue={}\n", issue.repo, issue.number);
        self.dated(root, &key)
    }

    pub(super) fn dated(mut self, root: &Path, evidence: &str) -> Self {
        self.clock = clock::Clock::new(root, &self.header, evidence).ok();
        self
    }

    pub(super) fn output(&mut self, digest: &str) {
        clock::record(&mut self.clock, "output", digest)
    }

    pub(super) fn observed<'a, T>(
        mut self,
        mut selection: Option<Approval>,
        members: impl IntoIterator<Item = &'a Member>,
        work: impl FnOnce(&mut Self) -> io::Result<T>,
    ) -> io::Result<T> {
        if let Some(approval) = &mut selection {
            writeln!(approval.record, "trace={}", self.header)?;
        }
        self.selection = selection;
        let result = work(&mut self);
        // Missing optional evidence must not change an approval or a stage outcome.
        let _ = skills::save(&self, members);
        result
    }

    pub(super) fn satisfied(&mut self) -> io::Result<()> {
        self.file.write_all(b"skip\tworkers\nskip\tcandidate\n")?;
        for label in ["workers", "candidate"] {
            clock::record(&mut self.clock, "skip", label);
        }
        Ok(())
    }

    pub(super) fn worker<T>(
        &mut self,
        member: &Member,
        work: impl FnOnce(Call<'_>) -> io::Result<T>,
    ) -> io::Result<T> {
        let call = Call {
            member,
            started: self.calls.entry(member.role.id).or_default(),
            selection: self.selection.as_mut(),
            // Simulated collaborators have stages but never incur adapter usage.
            file: (!self.evaluation || member.permit.is_some()).then_some(&mut self.usage),
        };
        Self::measure(
            &mut self.file,
            &mut self.clock,
            "worker",
            member.role.id,
            member.adapter.id,
            Instant::now,
            || work(call),
        )
    }

    pub(super) fn checks<T>(
        &mut self,
        name: &'static str,
        work: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<T> {
        Self::measure(
            &mut self.file,
            &mut self.clock,
            name,
            "-",
            "-",
            Instant::now,
            work,
        )
    }

    fn measure<T>(
        file: &mut File,
        clock: &mut Option<clock::Clock>,
        stage: &'static str,
        role: &'static str,
        adapter: &str,
        mut now: impl FnMut() -> Instant,
        work: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<T> {
        writeln!(file, "begin\t{stage}\t{role}\t{adapter}")?;
        let label = if role == "-" { stage } else { role };
        clock::record(clock, "begin", label);
        let start = now();
        let result = work();
        let ms = now().duration_since(start).as_millis();
        let outcome = if result.is_ok() { "ok" } else { "failed" };
        writeln!(file, "end\t{outcome}\t{ms}")?;
        clock::record(clock, "end", label);
        result.map_err(|error| super::stops::finish(file, label, error))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, time::Duration};

    #[test]
    fn stage_clock_excludes_waits_and_interruption_keeps_an_unfinished_record() {
        let tmp = Temp::new().unwrap();
        let dir = super::super::project::create_run(&tmp.path).unwrap();
        let mut trace = Trace::run(&dir, None).unwrap().dated(&tmp.path, "");
        let now = Instant::now();
        let mut times = [0, 0, 60000, 60007].into_iter();
        for name in ["base", "candidate"] {
            Trace::measure(
                &mut trace.file,
                &mut trace.clock,
                name,
                "-",
                "-",
                || now + Duration::from_millis(times.next().unwrap()),
                || Ok(()),
            )
            .unwrap();
        }
        let interrupted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            trace.checks::<()>("base", || panic!("interrupted"))
        }));
        assert!(interrupted.is_err());
        let file = dir.join("stages-v1.tsv");
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.ends_with(
            "begin\tbase\t-\t-\nend\tok\t0\nbegin\tcandidate\t-\t-\nend\tok\t7\nbegin\tbase\t-\t-\n"
        ));
        let history = dir.join(format!("history-{}.tsv", id(&dir).unwrap()));
        assert!(
            fs::read_to_string(history)
                .unwrap()
                .ends_with("\tbegin\tbase\n")
        );
        assert!(Trace::run(&dir, None).is_err());
        assert_eq!(fs::read_to_string(file).unwrap(), text);
    }
}
