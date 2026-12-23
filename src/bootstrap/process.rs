use std::{
    fs, io,
    os::unix::process::CommandExt,
    path::PathBuf,
    process::{Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

pub struct Temp {
    pub path: PathBuf,
}

impl Temp {
    pub fn new() -> io::Result<Self> {
        let out = Command::new("/usr/bin/mktemp")
            .arg("-d")
            .arg(std::env::temp_dir().join("factory.XXXXXXXXXX"))
            .output()?;
        if !out.status.success() {
            return Err(io::Error::other("Sem diretório temporário"));
        }
        let path = String::from_utf8(out.stdout).map_err(io::Error::other)?;
        Ok(Self {
            path: fs::canonicalize(path.trim_end())?,
        })
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub fn capture(
    command: &mut Command,
    input: &[u8],
    limit: Duration,
) -> io::Result<(ExitStatus, String)> {
    output(command.stderr(Stdio::null()), input, limit)
}

/// Capture the output and the error stream separately.
pub fn capture_errors(
    command: &mut Command,
    limit: Duration,
) -> io::Result<(ExitStatus, String, String)> {
    let temp = Temp::new()?;
    let path = temp.path.join("errors");
    let (status, out) = output(command.stderr(fs::File::create_new(&path)?), b"", limit)?;
    let errors = String::from_utf8_lossy(&fs::read(path)?).into_owned();
    Ok((status, out, errors))
}

fn output(
    command: &mut Command,
    input: &[u8],
    limit: Duration,
) -> io::Result<(ExitStatus, String)> {
    let temp = Temp::new()?;
    let output = temp.path.join("output");
    let request = temp.path.join("stdin");
    fs::write(&request, input)?;
    let file = fs::File::open(&request)?;
    fs::remove_file(&request)?;
    let child = command
        .process_group(0)
        .stdin(file)
        .stdout(fs::File::create_new(&output)?)
        .spawn()?;
    let status = wait(child, limit)?;
    Ok((status, fs::read_to_string(output)?))
}

fn wait(mut child: std::process::Child, limit: Duration) -> io::Result<ExitStatus> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if start.elapsed() >= limit {
            let _ = Command::new("/bin/kill")
                .args(["-KILL", "--", &format!("-{}", child.id())])
                .status();
            let _ = child.kill();
            child.wait()?;
            return Err(io::Error::new(io::ErrorKind::TimedOut, "Tempo esgotado"));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stops_a_slow_process() {
        let result = capture(
            Command::new("/bin/sleep").arg("3"),
            b"",
            Duration::from_millis(40),
        );
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::TimedOut);
    }
}
