//! The one project and repository this installation may work on, chosen once by its operator.
use super::{evidence, github, plan::save_private, stops};
use std::{
    env,
    ffi::OsString,
    fs::{self, File},
    io::{self, Error},
    path::{Path, PathBuf},
    process::ExitCode,
};

pub const USAGE: &str = "factory setup [--project <dir> [--replace]]";
const NONE: &str = "-";

struct Setup {
    project: String,
    repository: String,
}

impl Setup {
    fn parse(text: &str) -> io::Result<Self> {
        let setup = Self {
            project: evidence::field(text, "project")?.into(),
            repository: evidence::field(text, "repository")?.into(),
        };
        let known = setup.repository == NONE || github::slug(&setup.repository).is_some();
        evidence::require(
            known && Path::new(&setup.project).is_absolute() && setup.text() == text,
            "Configuração inválida",
        )?;
        Ok(setup)
    }

    fn text(&self) -> String {
        format!("project={}\nrepository={}\n", self.project, self.repository)
    }

    /// Read the project folder and its origin. A project without an origin stays local.
    fn detect(root: &Path) -> io::Result<Self> {
        let root = root.canonicalize()?;
        let top = github::git(&root, &["rev-parse", "--show-toplevel"])?;
        evidence::require(
            Path::new(&top).canonicalize()? == root,
            "Use a raiz do projeto Git",
        )?;
        let project = root.to_str().filter(|s| !s.contains(char::is_control));
        let project = project.ok_or(Error::other("Caminho do projeto inválido"))?;
        Ok(Self {
            project: project.into(),
            repository: origin(&root)?,
        })
    }

    fn covers(&self, root: &Path) -> bool {
        root.canonicalize()
            .is_ok_and(|root| root == Path::new(&self.project))
    }
}

fn origin(root: &Path) -> io::Result<String> {
    let remotes = github::git(root, &["remote"])?;
    if !remotes.lines().any(|name| name == "origin") {
        return Ok(NONE.into());
    }
    let url = github::git(root, &["remote", "get-url", "--all", "origin"])?;
    let slug = github::repository(&url).map(str::to_owned);
    slug.ok_or(Error::other("O origin não é um repositório de github.com"))
}

fn file() -> Option<PathBuf> {
    let dir = env::var_os("FACTORY_CONFIG_DIR").map(PathBuf::from);
    let home = || Some(PathBuf::from(env::var_os("HOME")?).join(".config/factory"));
    Some(dir.or_else(home)?.join("setup.txt"))
}

fn load(path: &Path) -> io::Result<Option<Setup>> {
    match path.symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        found => found?,
    };
    let file = evidence::open_regular(path, File::options().read(true))?;
    Setup::parse(&evidence::bounded(&file, 4096)?).map(Some)
}

fn current() -> io::Result<Option<Setup>> {
    file().map_or(Ok(None), |path| load(&path))
}

/// Refuse a repository other than the configured one before any request to GitHub.
pub(super) fn repository(slug: &str) -> io::Result<()> {
    let allowed = current()?.is_none_or(|setup| setup.repository.eq_ignore_ascii_case(slug));
    allowed
        .then_some(())
        .ok_or_else(|| stops::REPOSITORY.error())
}

// Where each command expects `--project`. Other commands keep it explicit.
fn position(args: &[OsString]) -> Option<usize> {
    let word = |index: usize| args.get(index).and_then(|arg| arg.to_str());
    match word(0)? {
        "run" | "plan" | "decide" | "deliver" | "chain" | "align" | "explain" | "board"
        | "feedback" | "discover" => Some(1),
        "qa" if word(1) == Some("verify") => Some(2),
        "qa" => Some(1),
        "task" if word(1) == Some("check") => Some(2),
        _ => None,
    }
}

fn apply(setup: &Setup, mut args: Vec<OsString>) -> io::Result<Vec<OsString>> {
    let given = args.windows(2).filter(|pair| pair[0] == "--project");
    let mut given = given.map(|pair| Path::new(&pair[1])).peekable();
    if given.peek().is_some() {
        evidence::require(
            given.all(|root| setup.covers(root)),
            "Projeto fora da configuração da factory",
        )?;
    } else if let Some(at) = position(&args) {
        args.splice(at..at, ["--project".into(), setup.project.clone().into()]);
    }
    Ok(args)
}

/// Keep every command inside the configured project, and fill it in when it was left out.
pub fn limit(args: Vec<OsString>) -> io::Result<Vec<OsString>> {
    if args.first().is_some_and(|command| command == "setup") {
        return Ok(args);
    }
    match current()? {
        Some(setup) => apply(&setup, args),
        None => Ok(args),
    }
}

fn save(path: &Path, setup: &Setup, replace: bool) -> io::Result<()> {
    let dir = path.parent().ok_or(Error::other("Pasta inválida"))?;
    fs::create_dir_all(dir)?;
    if !replace {
        return save_private(path, &setup.text()).map_err(|error| match error.kind() {
            io::ErrorKind::AlreadyExists => {
                Error::other("Já existe uma configuração. Use --replace para a trocar")
            }
            _ => error,
        });
    }
    let next = dir.join(format!("setup-{}.tmp", std::process::id()));
    save_private(&next, &setup.text())?;
    fs::rename(&next, path)
}

fn choose(args: &[OsString]) -> Option<io::Result<Setup>> {
    let path = file().ok_or(Error::other("Sem diretório pessoal"));
    let (root, replace) = match args {
        [] => {
            let setup = path.and_then(|path| load(&path));
            return Some(setup.and_then(|s| s.ok_or(Error::other("Ainda sem configuração"))));
        }
        [flag, root] if flag == "--project" => (root, false),
        [flag, root, last] if flag == "--project" && last == "--replace" => (root, true),
        _ => return None,
    };
    let setup = Setup::detect(Path::new(root));
    Some(setup.and_then(|setup| save(&path?, &setup, replace).map(|_| setup)))
}

pub fn start(args: &[OsString]) -> ExitCode {
    match choose(args) {
        None => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
        Some(Ok(setup)) => {
            print!("{}", setup.text());
            ExitCode::SUCCESS
        }
        Some(Err(error)) => {
            eprintln!("Configuração interrompida. {error}");
            ExitCode::FAILURE
        }
    }
}
