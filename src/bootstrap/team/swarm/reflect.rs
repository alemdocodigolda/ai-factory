//! Optional independent reviews of a local proposal. No conversation or project source is needed.
use super::{
    super::{
        eligibility::{Limits, destination},
        feedback::recurring::reflect::{Revision, draft},
        plan,
        replay::compare,
    },
    Job, current, private, project, request, require,
};
use std::{
    ffi::OsString,
    io::{self, Error, Write},
    path::Path,
    process::ExitCode,
};

const INVALID: &str = "reflect";

struct Proposal<'a> {
    root: &'a Path,
    revision: Revision,
    options: &'a [OsString],
}

fn proposal(args: &[OsString]) -> io::Result<Proposal<'_>> {
    let [
        project,
        dir,
        role,
        who,
        skill,
        id,
        case,
        target,
        evidence,
        path,
        options @ ..,
    ] = args
    else {
        return Err(Error::other(INVALID));
    };
    let flags = [project, role, skill, case, evidence].map(|s| s.to_str().unwrap_or_default());
    require(
        flags == ["--project", "--role", "--skill", "--case", "--evidence"],
        INVALID,
    )?;
    let root = Path::new(dir);
    let [role, skill, case] = [who, id, target].map(|s| s.to_str().unwrap_or_default());
    let revision = draft(root, role, skill, case, Path::new(path))?;
    let marker = root
        .join(".factory")
        .join(format!("reflect-{}.withdrawn", revision.hash));
    require(
        marker
            .symlink_metadata()
            .is_err_and(|e| e.kind() == io::ErrorKind::NotFound),
        "withdrawn",
    )?;
    Ok(Proposal {
        root,
        revision,
        options,
    })
}

struct Panel {
    jobs: [Job; 3],
    hash: String,
    review: String,
}

fn permits(options: &[OsString]) -> io::Result<(Limits<'_>, &OsString)> {
    let (parallel, tail) = request::limits(options)?;
    let (limits, rest) = Limits::parse(tail).ok_or(Error::other(INVALID))?;
    let [share, route] = rest else {
        return Err(Error::other(INVALID));
    };
    require(!parallel && share == "--share-proposal", INVALID)?;
    Ok((limits, route))
}

fn jobs(revision: &Revision, options: &[OsString]) -> io::Result<[Job; 3]> {
    let (limits, route) = permits(options)?;
    let team = request::team(&"--preset".into(), &"default".into())?;
    let reviewer = plan::member(&team, "reviewer")?;
    require(
        destination(reviewer.adapter).is_some_and(|d| d == route),
        INVALID,
    )?;
    let job = |seat, question: &str| {
        let task = format!(
            "Review only the proposed addition. {question}\n{}",
            revision.summary
        );
        request::job(reviewer, &limits, seat, "proposal", "Reflect", &task)
    };
    Ok([
        job(
            "scope",
            "Identify any unrelated change or weakened control.",
        )?,
        job(
            "regression",
            "Check whether the example would expose the reported problem.",
        )?,
        job(
            "privacy",
            "Check for sensitive data and unintended permissions.",
        )?,
    ])
}

impl Proposal<'_> {
    fn display(&self) -> String {
        let r = &self.revision;
        format!(
            "stage=reflect activated=false human_review=required\n{}evidence_sha256={}\nproposal_sha256={}\n",
            r.summary, r.evidence, r.hash
        )
    }

    fn panel(&self, args: &[OsString]) -> io::Result<Panel> {
        let jobs = jobs(&self.revision, self.options)?;
        let mut review = format!(
            "{}calls=3 mode=sequential max_concurrency=1 cost=unknown\n",
            self.display()
        );
        for job in &jobs {
            review.push_str(&job.row);
            review.push('\n');
        }
        let hash = request::digest(
            b"factory-reflect-panel-v1".to_vec(),
            &self.root.canonicalize()?,
            args,
            &review,
        )?;
        Ok(Panel { jobs, review, hash })
    }

    fn local(&self) -> io::Result<()> {
        if !self.options.is_empty() {
            let [l, left, r, right] = self.options else {
                return Err(Error::other(INVALID));
            };
            require(l == "--left" && r == "--right", INVALID)?;
            let revision = &self.revision;
            compare::reflect(
                revision.case.role,
                &revision.skill,
                revision.case.id,
                &revision.proposed,
                Path::new(left),
                Path::new(right),
            )
            .map_err(Error::other)?;
        }
        println!("{}calls=0", self.display());
        Ok(())
    }
}

fn approved(args: &[OsString], hash: &str, path: &Path) -> Result<(), &'static str> {
    let fresh = proposal(args).map_err(|_| "ineligible")?;
    let panel = fresh.panel(args).map_err(|_| "ineligible")?;
    current(fresh.root, path, panel.hash == hash)
}

impl Panel {
    fn run(&self, args: &[OsString], root: &Path, hash: &str) -> io::Result<()> {
        require(self.hash == hash, "approval")?;
        let path = project::factory_dir(root)?.join(format!("reflect-{hash}.tsv"));
        let mut record = private(&path)?;
        writeln!(record, "{}selection_sha256={hash}", self.review)?;
        let mut calls = 0;
        let result = self.collect(args, &path, &mut record, &mut calls);
        let coverage = if result.is_ok() {
            "complete"
        } else {
            "incomplete"
        };
        let report = format!(
            "coverage={coverage} calls_started={calls} activated=false human_review=required"
        );
        writeln!(record, "{report}")?;
        println!("{report}");
        result
    }

    fn collect(
        &self,
        args: &[OsString],
        path: &Path,
        record: &mut impl Write,
        calls: &mut usize,
    ) -> io::Result<()> {
        let mut notes = String::new();
        for job in &self.jobs {
            approved(args, &self.hash, path).map_err(Error::other)?;
            let outcome = job.send("");
            let started = usize::from(outcome.started);
            *calls += started;
            writeln!(
                record,
                "seat={} started={started} status={}",
                job.seat, outcome.status
            )?;
            let note = outcome.note.ok_or(Error::other("missing_review"))?;
            notes.push_str(&format!("{}\t{note}\n", job.seat));
        }
        approved(args, &self.hash, path).map_err(Error::other)?;
        let digest = project::sha256(notes.as_bytes())?;
        private(&path.with_extension("txt"))?.write_all(notes.as_bytes())?;
        writeln!(record, "summary_sha256={digest}")
    }
}

fn execute(args: &[OsString], approval: Option<&str>) -> io::Result<()> {
    let plan = proposal(args)?;
    if plan
        .options
        .first()
        .is_none_or(|first| first != "--max-calls")
    {
        require(approval.is_none(), "preview_only")?;
        return plan.local();
    }
    let panel = plan.panel(args)?;
    match approval {
        Some(hash) => panel.run(args, plan.root, hash),
        None => {
            println!("{}selection_sha256={}", panel.review, panel.hash);
            Ok(())
        }
    }
}

pub(super) fn start(args: &[OsString], approval: Option<&str>) -> ExitCode {
    match execute(args, approval) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => {
            eprintln!("reflect=inconclusive activated=false");
            ExitCode::FAILURE
        }
    }
}
