use std::{
    io::Write,
    process::{Command, Stdio},
};
pub fn models() -> Option<usize> {
    let response = super::checks::read(
        "/usr/bin/curl",
        &[
            "-q",
            "--noproxy",
            "*",
            "-fsS",
            "--max-time",
            "3",
            "--max-filesize",
            "1048576",
            "http://127.0.0.1:11434/api/tags",
        ],
    );
    model_count(response?.as_bytes())
}

fn model_count(data: &[u8]) -> Option<usize> {
    let mut child = Command::new("/usr/bin/plutil")
        .args([
            "-extract", "models", "raw", "-expect", "array", "-o", "-", "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let written = child.stdin.take()?.write_all(data);
    let output = child.wait_with_output().ok()?;
    written.ok()?;
    if !output.status.success() {
        return None;
    }
    std::str::from_utf8(&output.stdout)
        .ok()?
        .trim()
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_only_valid_model_arrays() {
        assert_eq!(model_count(br#"{"models":[]}"#), Some(0));
        assert_eq!(
            model_count(br#"{"models":[{"name":"PRIVATE_MARKER"}]}"#),
            Some(1)
        );
        assert_eq!(model_count(br#"{"models":"wrong"}"#), None);
        assert_eq!(model_count(b"broken"), None);
    }
}
