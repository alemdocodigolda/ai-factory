//! Keeps a provider's client away from the operator's projects, whatever options it honours.
use super::process::Temp;
use std::{
    fs,
    io::{self, Error, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Command,
};

// The client keeps its network and a private folder. It can read what it needs of its own state
// but never write there: a client that fails to read a file may replace it with an empty one.
// Allow and deny name the same operations, because a wildcard does not reopen a narrower one.
const PROFILE: &str = r#"
(version 1)
(allow default)
(deny appleevent-send)
(deny file-read-data file-read-xattr file-write*
    (subpath "/Users") (subpath "/System/Volumes/Data/Users") (subpath "/Volumes"))
(allow file-read-data file-read-xattr (literal (param "PROGRAM")))
(allow file-read-data file-read-xattr file-write* (subpath (param "WORK")))
"#;

// Codex runs from its own packages and keeps everything else in a private state folder.
const CODEX: &str = r#"
(allow file-read-data file-read-xattr (subpath (string-append (param "STATE") "/packages")))
"#;

// Claude keeps its sign-in in the login keychain. Its past sessions stay closed.
const CLAUDE: &str = r#"
(allow file-read-data file-read-xattr
    (subpath (param "KEYCHAIN")) (subpath (param "STATE"))
    (literal (string-append (param "STATE") ".json")))
(deny file-read-data file-read-xattr
    (subpath (string-append (param "STATE") "/projects"))
    (subpath (string-append (param "STATE") "/file-history"))
    (subpath (string-append (param "STATE") "/sessions"))
    (literal (string-append (param "STATE") "/history.jsonl")))
"#;

/// A copy of the sign-in file for one call. The client may renew it, and the original must follow.
struct SignIn {
    original: PathBuf,
    copy: PathBuf,
    before: Vec<u8>,
}

impl SignIn {
    /// A client without a sign-in file may still have another way to sign in.
    fn lend(original: &Path, copy: PathBuf) -> io::Result<Option<Self>> {
        let original = match original.canonicalize() {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            found => found?,
        };
        let before = fs::read(&original)?;
        write_private(&copy, &before)?;
        Ok(Some(Self {
            original,
            copy,
            before,
        }))
    }

    /// Save a complete renewal, unless the original changed in the meantime.
    fn keep(&self) -> io::Result<()> {
        let after = fs::read(&self.copy)?;
        let whole = after.trim_ascii();
        let renewed = after != self.before && whole.starts_with(b"{") && whole.ends_with(b"}");
        if !renewed || fs::read(&self.original)? != self.before {
            return Ok(());
        }
        let name = format!("json.factory-{}", std::process::id());
        let next = self.original.with_extension(name);
        write_private(&next, &after)?;
        fs::rename(next, &self.original)
    }
}

fn write_private(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut options = fs::File::options();
    let file = options.write(true).create_new(true).mode(0o600).open(path);
    file?.write_all(data)
}

/// One call to a client, with a private folder that disappears with it.
pub(super) struct Client {
    pub command: Command,
    sign_in: Option<SignIn>,
    _folder: Temp,
}

impl Client {
    /// Keep a sign-in that the client renewed. The answer is already paid for, so only warn.
    pub fn finish(&self) {
        if let Some(Err(error)) = self.sign_in.as_ref().map(SignIn::keep) {
            eprintln!("A sessão renovada do cliente não foi guardada. {error}");
        }
    }
}

/// The operator's sandbox for the checks already closes these folders, and sandboxes cannot nest.
fn closed(users: &Path) -> bool {
    fs::read_dir(users).is_err_and(|e| e.kind() == io::ErrorKind::PermissionDenied)
}

/// Prepare `program` behind the barrier. Only macOS provides one, and only macOS can run the checks.
pub(super) fn client(id: &str, program: &Path) -> io::Result<Client> {
    within(id, program, Path::new("/Users"))
}

fn within(id: &str, program: &Path, users: &Path) -> io::Result<Client> {
    let folder = Temp::new()?;
    if !cfg!(target_os = "macos") || closed(users) {
        let mut command = Command::new(program);
        command.current_dir(&folder.path);
        return Ok(Client {
            command,
            sign_in: None,
            _folder: folder,
        });
    }
    let home = std::env::home_dir().ok_or(Error::other("Sem diretório pessoal"))?;
    confined(id, program, folder, &home.canonicalize()?)
}

fn confined(id: &str, program: &Path, folder: Temp, home: &Path) -> io::Result<Client> {
    let mut command = Command::new("/usr/bin/sandbox-exec");
    let keychain = home.join("Library/Keychains");
    let state = home.join(format!(".{id}"));
    for (name, path) in [
        ("PROGRAM", program),
        ("WORK", &folder.path),
        ("STATE", &state),
        ("KEYCHAIN", &keychain),
    ] {
        command.arg("-D").arg(format!("{name}={}", path.display()));
    }
    let (rules, sign_in) = if id == "codex" {
        let private = folder.path.join("state");
        fs::create_dir(&private)?;
        command.env("CODEX_HOME", &private);
        command.env_remove("CODEX_SQLITE_HOME");
        let copy = private.join("auth.json");
        (CODEX, SignIn::lend(&state.join("auth.json"), copy)?)
    } else {
        (CLAUDE, None)
    };
    command.arg("-p").arg(format!("{PROFILE}{rules}"));
    let work = folder.path.join("work");
    fs::create_dir(&work)?;
    command.arg(program).current_dir(work);
    Ok(Client {
        command,
        sign_in,
        _folder: folder,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn start(id: &str, home: &Path) -> Client {
        let folder = Temp::new().unwrap();
        confined(id, Path::new("/opt/client"), folder, home).unwrap()
    }

    #[test]
    fn each_client_receives_only_its_own_state() {
        let home = Temp::new().unwrap();
        let state = |id| format!("STATE={}/.{id}", home.path.display());
        for (id, other) in [("codex", "claude"), ("claude", "codex")] {
            let client = start(id, &home.path);
            let command = &client.command;
            assert_eq!(command.get_program(), "/usr/bin/sandbox-exec");
            let args = command.get_args().map(|arg| arg.to_str().unwrap());
            let args = args.collect::<Vec<_>>();
            let folder = client._folder.path.display();
            assert!(args.contains(&&*state(id)) && !args.contains(&&*state(other)));
            assert!(args.contains(&&*format!("WORK={folder}")));
            assert_eq!(args.last(), Some(&"/opt/client"));
            let work = command.get_current_dir().unwrap();
            assert!(work.starts_with(&client._folder.path));
            assert_eq!(fs::read_dir(work).unwrap().count(), 0);
            let profile = args[args.len() - 2];
            assert!(profile.starts_with(PROFILE));
            assert_eq!(profile.contains("KEYCHAIN"), id == "claude");
            assert_eq!(profile.contains("/packages"), id == "codex");
            // Only the private folder is writable among the personal folders.
            assert_eq!(profile.matches("file-write*").count(), 2);
            assert!(!profile.contains("allow file-read*"));
            let private = command.get_envs().any(|(name, _)| name == "CODEX_HOME");
            assert_eq!(private, id == "codex");
        }
    }

    #[test]
    fn a_renewed_sign_in_returns_to_its_owner() {
        let home = Temp::new().unwrap();
        let state = home.path.join(".codex");
        fs::create_dir(&state).unwrap();
        let original = state.join("auth.json");
        let read = || fs::read_to_string(&original).unwrap();
        for (renewed, outside, kept) in [
            (r#"{"a":1}"#, r#"{"a":1}"#, r#"{"a":1}"#),
            ("{\"a\":2}\n", r#"{"a":1}"#, "{\"a\":2}\n"),
            // An interrupted write or a newer sign-in never replaces a good one.
            (r#"{"a":"#, r#"{"a":1}"#, r#"{"a":1}"#),
            (r#"a":2}"#, r#"{"a":1}"#, r#"{"a":1}"#),
            ("", r#"{"a":1}"#, r#"{"a":1}"#),
            (r#"{"a":2}"#, r#"{"a":3}"#, r#"{"a":3}"#),
        ] {
            fs::write(&original, r#"{"a":1}"#).unwrap();
            let client = start("codex", &home.path);
            let copy = client._folder.path.join("state/auth.json");
            assert_eq!(fs::read_to_string(&copy).unwrap(), read());
            let mode = fs::metadata(&copy).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
            fs::write(&copy, renewed).unwrap();
            fs::write(&original, outside).unwrap();
            client.finish();
            assert_eq!(read(), kept, "{renewed}");
            assert_eq!(fs::read_dir(&state).unwrap().count(), 1);
        }
    }

    #[test]
    fn folders_that_are_already_closed_need_no_second_barrier() {
        let temp = Temp::new().unwrap();
        assert!(!closed(&temp.path) && !closed(&temp.path.join("absent")));
        let users = temp.path.join("users");
        fs::create_dir(&users).unwrap();
        fs::set_permissions(&users, fs::Permissions::from_mode(0o000)).unwrap();
        let program = Path::new("/bin/ls");
        let started = within("codex", program, &users).unwrap();
        // Leave a folder that the cleanup can remove.
        fs::set_permissions(&users, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(started.command.get_program(), program);
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn a_client_cannot_list_personal_folders() {
        let list = |path: &str| {
            let mut client = client("claude", Path::new("/bin/ls")).unwrap();
            client.command.arg(path).output().unwrap()
        };
        let output = list("/Users");
        assert!(!output.status.success() && output.stdout.is_empty());
        assert!(list("/usr").status.success());
    }
}
