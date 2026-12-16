mod alerts;
mod answer;
mod decision;
pub(in crate::bootstrap) mod efficiency;
mod history;
mod inbox;
mod interactive;
mod metrics;
mod progress;
mod queue;
pub(super) mod receipt;
mod report;
mod view;

use super::{super::process::Temp, evidence::validate_id};
pub(in super::super) use decision::decide;
pub(super) use decision::{allows_delivery, issue_revision, recorded, reviewed_revision};
pub(super) use report::{completed_profile, ids, pilot_check_failed, task_key};
use std::{
    ffi::OsString,
    fs,
    io::{self, Write},
    path::Path,
    process::ExitCode,
    sync::mpsc,
    time::Duration,
};

struct Options<'a> {
    root: &'a Path,
    run: Option<&'a str>,
    english: bool,
    mode: Mode,
}

enum Mode {
    Snapshot,
    Watch { notify: bool },
    Interactive,
}

fn mode(args: &[OsString], project: bool) -> (&[OsString], Mode) {
    match args {
        [rest @ .., w, n] if project && w == "--watch" && n == "--notify" => {
            (rest, Mode::Watch { notify: true })
        }
        [rest @ .., flag] if flag == "--watch" => (rest, Mode::Watch { notify: false }),
        [rest @ .., flag] if project && flag == "--interactive" => (rest, Mode::Interactive),
        _ => (args, Mode::Snapshot),
    }
}

fn selection(args: &[OsString]) -> Option<(Option<&str>, &[OsString])> {
    if let [key, id, rest @ ..] = args
        && key == "--run"
    {
        let id = id.to_str()?;
        validate_id(id).ok()?;
        return Some((Some(id), rest));
    }
    Some((None, args))
}

fn language(args: &[OsString]) -> Option<bool> {
    match args {
        [] => Some(false),
        [lang, en] if lang == "--lang" && en == "en" => Some(true),
        [lang, pt] if lang == "--lang" && pt == "pt" => Some(false),
        _ => None,
    }
}

fn project_dir(root: &Path) -> bool {
    root.symlink_metadata().is_ok_and(|info| info.is_dir())
}

fn private_record(root: &Path, name: &str, error: &'static str) -> io::Result<String> {
    use super::evidence::{bounded, open_regular, require};
    use std::{fs::File, io::Error, os::unix::fs::MetadataExt};

    let dir = root.join(".factory");
    require(project_dir(root) && project_dir(&dir), error)?;
    let path = dir.join(name);
    let file = open_regular(&path, File::options().read(true))?;
    require(file.metadata()?.mode() & 0o077 == 0, error)?;
    let text = bounded(&file, 65536)?;
    text.ends_with('\n')
        .then_some(text)
        .ok_or(Error::other(error))
}

fn project_record(root: &Path, name: &str) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let text = private_record(root, name, "Registo inválido").ok()?;
    let project = root.symlink_metadata().ok()?;
    let header = format!("v1\t{}:{}\n", project.dev(), project.ino());
    text.strip_prefix(&header).map(str::to_owned)
}

fn options(args: &[OsString]) -> Option<Options<'_>> {
    let [project, root, tail @ ..] = args else {
        return None;
    };
    let root = Path::new(root).components().as_path();
    if project != "--project" || !project_dir(root) {
        return None;
    }
    let (run, tail) = selection(tail)?;
    let (tail, mode) = mode(tail, run.is_none());
    Some(Options {
        root,
        run,
        english: language(tail)?,
        mode,
    })
}

pub fn board(args: &[OsString]) -> ExitCode {
    let Some(opts) = options(args) else {
        eprintln!(
            "factory board --project <dir> [--run <id>] [--lang pt|en] [--watch [--notify] | --interactive]"
        );
        return ExitCode::from(2);
    };
    let page = |host: Option<&str>, alerts: Option<&mut alerts::Session>| {
        let mut metrics = metrics::Summary::default();
        let mut tasks = report::tasks(opts.root, opts.run, &mut metrics);
        if opts.run.is_none() {
            metrics
                .history
                .reviews(opts.root, &mut tasks, host.is_some());
        }
        if let Some(session) = alerts {
            session.observe(&tasks, opts.english, alerts::send);
        }
        view::render(
            tasks,
            opts.english,
            matches!(opts.mode, Mode::Watch { .. }),
            metrics,
            host,
        )
    };
    let result = match opts.mode {
        Mode::Interactive => interactive::serve(opts.root, |host| page(Some(host), None)),
        Mode::Watch { notify } => {
            let mut session = notify.then(alerts::Session::default);
            watch(|| page(None, session.as_mut()))
        }
        Mode::Snapshot => io::stdout().write_all(page(None, None).as_bytes()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => {
            eprintln!(
                "{}",
                if opts.english {
                    "Board unavailable"
                } else {
                    "Quadro indisponível"
                }
            );
            ExitCode::FAILURE
        }
    }
}

fn replace_page(path: &Path, contents: &str) -> io::Result<()> {
    let temp = path.with_extension("tmp");
    fs::File::create_new(&temp)?.write_all(contents.as_bytes())?;
    fs::rename(temp, path)
}

fn watch(mut page: impl FnMut() -> String) -> io::Result<()> {
    let dir = Temp::new()?;
    let path = dir.path.join("board.html");
    let input = stop_on_enter();
    let mut previous = String::new();
    loop {
        let html = page();
        if html != previous {
            replace_page(&path, &html)?;
            if previous.is_empty() {
                writeln!(io::stdout(), "{}", path.display())?;
                io::stdout().flush()?;
            }
            previous = html;
        }
        if input.recv_timeout(Duration::from_secs(2)).is_ok() {
            return Ok(());
        }
    }
}

fn stop_on_enter() -> mpsc::Receiver<()> {
    let (stop, input) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = io::stdin().read_line(&mut String::new());
        let _ = stop.send(());
    });
    input
}
