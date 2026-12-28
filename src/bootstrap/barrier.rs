//! Keeps a provider's client away from the operator's projects, whatever options it honours.
use std::{
    fs,
    io::{self, Error},
    path::Path,
    process::Command,
};

// The client keeps its network and an empty working directory. It can read its own state but
// never write there: a client that fails to read a file may replace it with an empty one.
// Allow and deny name the same operations, because a wildcard does not reopen a narrower one.
const PROFILE: &str = r#"
(version 1)
(allow default)
(deny appleevent-send)
(deny file-read-data file-read-xattr file-write*
    (subpath "/Users") (subpath "/System/Volumes/Data/Users") (subpath "/Volumes"))
(allow file-read-data file-read-xattr
    (literal (param "PROGRAM")) (subpath (param "STATE"))
    (literal (string-append (param "STATE") ".json")))
(deny file-read-data file-read-xattr
    (subpath (string-append (param "STATE") "/projects"))
    (subpath (string-append (param "STATE") "/file-history"))
    (subpath (string-append (param "STATE") "/sessions"))
    (subpath (string-append (param "STATE") "/archived_sessions"))
    (literal (string-append (param "STATE") "/history.jsonl")))
(allow file-read-data file-read-xattr file-write* (subpath (param "WORK")))
"#;

// Claude keeps its sign-in in the login keychain.
const KEYCHAIN: &str = r#"(allow file-read-data file-read-xattr (subpath (param "KEYCHAIN")))"#;

/// The operator's sandbox for the checks already closes these folders, and sandboxes cannot nest.
fn closed(users: &Path) -> bool {
    fs::read_dir(users).is_err_and(|e| e.kind() == io::ErrorKind::PermissionDenied)
}

/// Start `program` behind the barrier. Only macOS provides one, and only macOS can run the checks.
pub(super) fn command(id: &str, program: &Path, work: &Path) -> io::Result<Command> {
    within(id, program, work, Path::new("/Users"))
}

fn within(id: &str, program: &Path, work: &Path, users: &Path) -> io::Result<Command> {
    if !cfg!(target_os = "macos") || closed(users) {
        return Ok(Command::new(program));
    }
    let home = std::env::home_dir().ok_or(Error::other("Sem diretório pessoal"))?;
    Ok(confined(id, program, work, &home.canonicalize()?))
}

fn confined(id: &str, program: &Path, work: &Path, home: &Path) -> Command {
    let mut command = Command::new("/usr/bin/sandbox-exec");
    let keychain = home.join("Library/Keychains");
    let state = home.join(format!(".{id}"));
    for (name, path) in [
        ("PROGRAM", program),
        ("WORK", work),
        ("STATE", &state),
        ("KEYCHAIN", &keychain),
    ] {
        command.arg("-D").arg(format!("{name}={}", path.display()));
    }
    let extra = if id == "claude" { KEYCHAIN } else { "" };
    command.arg("-p").arg(format!("{PROFILE}{extra}"));
    command.arg(program);
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(id: &str) -> Vec<String> {
        let [program, work, home] = ["/opt/client", "/tmp/work", "/Users/me"].map(Path::new);
        let command = confined(id, program, work, home);
        assert_eq!(command.get_program(), "/usr/bin/sandbox-exec");
        let args = command.get_args();
        args.map(|arg| arg.to_str().unwrap().to_owned()).collect()
    }

    #[test]
    fn each_client_receives_only_its_own_state() {
        for (id, other, keychain) in [("codex", "claude", false), ("claude", "codex", true)] {
            let args = arguments(id);
            assert!(args.contains(&format!("STATE=/Users/me/.{id}")));
            assert!(args.contains(&"WORK=/tmp/work".into()));
            assert_eq!(args.last().unwrap(), "/opt/client");
            let profile = &args[args.len() - 2];
            assert!(profile.starts_with(PROFILE));
            assert_eq!(profile.contains("KEYCHAIN"), keychain);
            // Only the working directory is writable among the personal folders.
            assert_eq!(profile.matches("file-write*").count(), 2);
            assert!(!profile.contains("allow file-read*"));
            assert!(!args.iter().any(|arg| arg.contains(&format!(".{other}"))));
        }
    }

    #[test]
    fn folders_that_are_already_closed_need_no_second_barrier() {
        use std::os::unix::fs::PermissionsExt;
        let temp = super::super::process::Temp::new().unwrap();
        assert!(!closed(&temp.path) && !closed(&temp.path.join("absent")));
        let users = temp.path.join("users");
        fs::create_dir(&users).unwrap();
        fs::set_permissions(&users, fs::Permissions::from_mode(0o000)).unwrap();
        let program = Path::new("/bin/ls");
        let started = within("codex", program, &temp.path, &users).unwrap();
        assert_eq!(started.get_program(), program);
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn a_client_cannot_list_personal_folders() {
        let temp = super::super::process::Temp::new().unwrap();
        let mut list = command("codex", Path::new("/bin/ls"), &temp.path).unwrap();
        let output = list.arg("/Users").output().unwrap();
        assert!(!output.status.success() && output.stdout.is_empty());
        let mut own = command("codex", Path::new("/bin/ls"), &temp.path).unwrap();
        assert!(own.arg("/usr").output().unwrap().status.success());
    }
}
