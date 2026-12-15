pub(super) mod reader;
pub(super) mod usage;
use super::{Member, evidence::validate_id, selection::Approval};
use crate::bootstrap::process::Temp;
use std::{
    fs::File,
    io::{self, Error, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    time::Instant,
};
pub(super) use usage::Call;

pub(super) struct Trace {
    file: File,
    usage: File,
    evaluation: bool,
    header: String,
    selection: Option<Approval>,
}

fn id(dir: &Path) -> io::Result<&str> {
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    validate_id(name)?;
    Ok(name)
}

impl Trace {
    pub(super) fn plan(dir: &Path) -> io::Result<Self> {
        let attempt = id(dir)?;
        Self::open(dir, "stages-v1.tsv", "plan", attempt, attempt)
    }

    pub(super) fn qa(path: &Path) -> io::Result<Self> {
        let dir = path.parent().ok_or(Error::other("Plano inválido"))?;
        let temp = Temp::new()?;
        let attempt = id(&temp.path)?;
        Self::open(dir, &format!("qa-{attempt}.tsv"), "qa", attempt, id(dir)?)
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
            selection: None,
        })
    }

    pub(super) fn selected(mut self, mut selection: Option<Approval>) -> io::Result<Self> {
        if let Some(approval) = &mut selection {
            writeln!(approval.record, "trace={}", self.header)?;
        }
        self.selection = selection;
        Ok(self)
    }

    pub(super) fn satisfied(&mut self) -> io::Result<()> {
        self.file.write_all(b"skip\tworkers\nskip\tcandidate\n")
    }

    pub(super) fn worker<T>(
        &mut self,
        member: &Member,
        work: impl FnOnce(Call<'_>) -> io::Result<T>,
    ) -> io::Result<T> {
        let call = Call {
            member,
            selection: self.selection.as_mut(),
            // Simulated collaborators have stages but never incur adapter usage.
            file: (!self.evaluation || member.permit.is_some()).then_some(&mut self.usage),
        };
        Self::measure(
            &mut self.file,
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
        Self::measure(&mut self.file, name, "-", "-", Instant::now, work)
    }

    fn measure<T>(
        file: &mut File,
        stage: &'static str,
        role: &'static str,
        adapter: &str,
        mut now: impl FnMut() -> Instant,
        work: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<T> {
        writeln!(file, "begin\t{stage}\t{role}\t{adapter}")?;
        let start = now();
        let result = work();
        let ms = now().duration_since(start).as_millis();
        let outcome = if result.is_ok() { "ok" } else { "failed" };
        writeln!(file, "end\t{outcome}\t{ms}")?;
        let label = if role == "-" { stage } else { role };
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
        let mut trace = Trace::run(&tmp.path, None).unwrap();
        let now = Instant::now();
        let mut times = [0, 0, 60000, 60007].into_iter();
        for name in ["base", "candidate"] {
            Trace::measure(
                &mut trace.file,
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
        let file = tmp.path.join("stages-v1.tsv");
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.ends_with(
            "begin\tbase\t-\t-\nend\tok\t0\nbegin\tcandidate\t-\t-\nend\tok\t7\nbegin\tbase\t-\t-\n"
        ));
        assert!(Trace::run(&tmp.path, None).is_err());
        assert_eq!(fs::read_to_string(file).unwrap(), text);
    }
}
