use super::{
    MAX_GOAL_BYTES, Profile,
    evidence::{bounded, digest, field, open_regular, require},
    github, project, scope,
    stages::clock::project_id,
};
use std::{
    env,
    ffi::OsString,
    fs::File,
    io::{self, Error},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, ExitCode},
};

pub const USAGE: &str = "factory task check --project <dir> --profile rust|node --local-task <id>";

pub fn check(args: &[OsString]) -> Option<ExitCode> {
    let [action, project, root, kind, profile, selector, id] = args else {
        return None;
    };
    if [action, project, kind, selector].map(|s| s.to_str().unwrap_or_default())
        != ["check", "--project", "--profile", "--local-task"]
    {
        return None;
    }
    let id = id.to_str()?;
    if !valid_id(id) {
        return None;
    }
    let profile = Profile::parse(profile.to_str()?)?;
    Some(match load(Path::new(root), profile, id) {
        Ok((_, report)) => {
            print!("{report}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("Tarefa local recusada. {err}");
            ExitCode::FAILURE
        }
    })
}

pub(super) fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id.bytes().enumerate().all(|(i, b)| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || (i > 0 && b"-_".contains(&b))
        })
}

fn validate(text: &str) -> io::Result<()> {
    let mut lines = text.lines();
    let matches = |line: &str, prefix: &str| {
        line.strip_prefix(prefix)
            .is_some_and(|s| !s.trim().is_empty() && !s.chars().any(char::is_control))
    };
    let format =
        "Use title=, goal= e critérios consecutivos CA-01=, CA-02=, um por linha e com texto.";
    for key in ["title=", "goal=", "CA-01="] {
        require(lines.next().is_some_and(|s| matches(s, key)), format)?;
    }
    for (index, line) in lines.enumerate() {
        require(matches(line, &format!("CA-{:02}=", index + 2)), format)?;
    }
    Ok(())
}

fn read(root: &Path, path: &str) -> io::Result<String> {
    let hint = "Use .factory/tasks/<id>.txt sem ligações no ficheiro nem nas pastas.";
    for dir in [
        root.components().as_path(),
        &root.join(".factory"),
        &root.join(".factory/tasks"),
    ] {
        require(dir.symlink_metadata().is_ok_and(|m| m.is_dir()), hint)?;
    }
    let file = open_regular(&root.join(path), File::options().read(true))
        .map_err(|_| Error::other(hint))?;
    require(
        file.metadata()?.permissions().mode() & 0o077 == 0,
        "Use permissões 600 no ficheiro da tarefa.",
    )?;
    let text = bounded(&file, MAX_GOAL_BYTES as u64)
        .map_err(|_| Error::other("Use texto UTF-8 até 2000 bytes."))?;
    validate(&text)?;
    Ok(text)
}

pub(super) fn git(root: &Path) -> Command {
    let mut git = Command::new("git");
    git.current_dir(root)
        .env_clear()
        .env(
            "PATH",
            env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into()),
        )
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_COUNT", "3")
        .env("GIT_CONFIG_KEY_0", "core.fsmonitor")
        .env("GIT_CONFIG_VALUE_0", "false")
        .env("GIT_CONFIG_KEY_1", "core.hooksPath")
        .env("GIT_CONFIG_VALUE_1", "/dev/null")
        .env("GIT_CONFIG_KEY_2", "user.useConfigOnly")
        .env("GIT_CONFIG_VALUE_2", "true")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_NO_LAZY_FETCH", "1");
    git
}

fn inspect(root: &Path, args: &[&str]) -> io::Result<String> {
    github::invoke(git(root).args(args), b"").map_err(|_| {
        Error::other("Confirme o Git no PATH e uma raiz Git local com um primeiro commit.")
    })
}

fn check_filters(root: &Path) -> io::Result<()> {
    let keys = inspect(
        root,
        &["config", "--name-only", "--list", "--null", "--includes"],
    )?;
    require(
        !keys.split_terminator('\0').any(|k| {
            k.starts_with("filter.") && (k.ends_with(".clean") || k.ends_with(".process"))
        }),
        "Use uma cópia local sem filtros Git externos de leitura.",
    )
}

fn check_index(root: &Path, task: &str) -> io::Result<()> {
    let index = inspect(root, &["ls-files", "-v", "--stage", "--full-name", "-z"])?;
    for entry in index.split_terminator('\0') {
        let (info, path) = entry
            .split_once('\t')
            .ok_or(Error::other("Confirme o índice Git."))?;
        require(
            info.starts_with("H "),
            "Use um índice Git sem conflitos, assume-unchanged ou skip-worktree.",
        )?;
        require(
            !info.starts_with("H 160000 "),
            "Use uma cópia sem submódulos.",
        )?;
        require(
            !task.eq_ignore_ascii_case(path),
            "Use um ficheiro privado não versionado.",
        )?;
    }
    Ok(())
}

fn baseline(root: &Path, profile: Profile, task: &str) -> io::Result<(String, String)> {
    let revision = inspect(root, &["rev-parse", "HEAD"])?;
    // Check the configuration and index before status can run filters or skip files.
    check_filters(root)?;
    check_index(root, task)?;
    let base = profile
        .snapshot(root)
        .map_err(|_| Error::other("Confirme o perfil, os manifestos e as pastas src e tests."))?;
    scope::inventory(&base)?;
    let digest = project::digest(&base)?;
    require(
        github::checkout(|args| inspect(root, args))? == revision,
        "O HEAD mudou durante a leitura. Repita a verificação.",
    )?;
    Ok((revision, digest))
}

pub(super) fn load(root: &Path, profile: Profile, id: &str) -> io::Result<(String, String)> {
    require(valid_id(id), "Identificador de tarefa local inválido.")?;
    let path = format!(".factory/tasks/{id}.txt");
    let text = read(root, &path)?;
    let (revision, base) = baseline(root, profile, &path)?;
    let header = format!(
        "local_task=local:{id}\nproject_sha256={}\nprofile={profile:?}\nrevision={revision}\nbase_sha256={base}\ntask_sha256={}\n",
        project_id(root)?,
        project::sha256(text.as_bytes())?,
    );
    let digest = project::sha256(header.as_bytes())?;
    Ok((text, format!("{header}review_sha256={digest}\n")))
}

pub(super) fn marked(text: &str) -> bool {
    text.lines().any(|line| {
        matches!(
            line.split_once('='),
            Some((
                "local_task" | "task_sha256" | "task_review_sha256" | "project_sha256",
                _
            ))
        )
    })
}

pub(super) fn mixed(text: &str) -> bool {
    marked(text)
        && text.lines().any(|line| {
            matches!(
                line.split_once('='),
                Some((
                    "task" | "repository" | "issue" | "branch" | "goal_sha256",
                    _
                ))
            )
        })
}

pub(super) fn identity(text: &str) -> Option<&str> {
    let id = field(text, "local_task").ok()?.strip_prefix("local:")?;
    let revision = field(text, "revision").ok()?;
    if mixed(text)
        || !valid_id(id)
        || !matches!(revision.len(), 40 | 64)
        || !revision.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    ["project_sha256", "task_sha256", "task_review_sha256"]
        .iter()
        .all(|key| digest(text, key).is_ok())
        .then_some(id)
}

pub(super) fn version(text: &str) -> Option<(&str, &str)> {
    let id = identity(text)?;
    let hash = digest(text, "task_sha256").ok()?;
    Some((id, &hash[..12]))
}

pub(super) fn reference(text: &str) -> Option<String> {
    let (id, version) = version(text)?;
    Some(format!("Local · {id} · {version}"))
}

// The run already records its profile and base. Keep the task review distinct from a QA approval.
pub(super) fn input(root: &Path, profile: Profile, id: &str) -> io::Result<(String, String)> {
    let (goal, header) = load(root, profile, id)?;
    Ok((goal, run_header(&header)?))
}

pub(super) fn run_header(header: &str) -> io::Result<String> {
    Ok(format!(
        "local_task={}\nproject_sha256={}\nrevision={}\ntask_sha256={}\ntask_review_sha256={}\n",
        field(header, "local_task")?,
        field(header, "project_sha256")?,
        field(header, "revision")?,
        field(header, "task_sha256")?,
        field(header, "review_sha256")?,
    ))
}

pub(super) fn current(root: &Path, profile: Profile, evidence: &str) -> io::Result<()> {
    if let Some(plan) = plan_id(evidence)? {
        return super::plan::qa::recheck(root, plan, evidence);
    }
    let id = field(evidence, "local_task")?
        .strip_prefix("local:")
        .ok_or(Error::other("Tarefa local inválida"))?;
    require(
        input(root, profile, id)?.1 == evidence,
        "Tarefa local desatualizada",
    )
}

pub(super) fn plan_id(text: &str) -> io::Result<Option<&str>> {
    if text.lines().any(|line| {
        matches!(
            line.split_once('='),
            Some(("plan_id" | "plan_sha256" | "review_sha256", _))
        )
    }) {
        return field(text, "plan_id").map(Some);
    }
    Ok(None)
}
