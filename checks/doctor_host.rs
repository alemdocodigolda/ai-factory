use std::{fs, os::unix::fs::PermissionsExt, process::Command};

#[test]
fn doctor_reports_only_a_timely_direct_start() {
    let dir = std::env::temp_dir().join(format!("factory-probe-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let node = dir.join("node");
    let probe = |path: &str, body: &str| {
        fs::write(&node, body).unwrap();
        fs::set_permissions(&node, fs::Permissions::from_mode(0o700)).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_factory"))
            .args(["doctor", "--lang", "en"])
            .current_dir(&dir)
            .env_clear()
            .env("PATH", path)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0));
        assert!(out.stderr.is_empty());
        String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .find_map(|line| line.strip_prefix("node: "))
            .unwrap()
            .to_string()
    };
    // The second timed probe gives a surviving helper time to leave its marker.
    let wrapper = probe(
        ".",
        "#!/bin/sh\n(: > started; /bin/sleep 3; : > continued) &\nwait\n",
    );
    let slow = probe(".", "#!/bin/sh\nexec /bin/sleep 2.5\n");
    let text = probe(".", ": > interpreted\nexit 0\n");
    let valid = "#!/bin/sh\n[ \"$#\" = 1 ] && [ \"$1\" = --version ]\n";
    let dot = probe(".", valid);
    let empty = probe(":", valid);
    let started = dir.join("started").exists();
    let continued = dir.join("continued").exists();
    let interpreted = dir.join("interpreted").exists();
    fs::remove_dir_all(&dir).unwrap();

    assert!(started, "the wrapper did not start its helper");
    assert_eq!(wrapper, "failed to start");
    assert!(!continued, "the helper continued after the timeout");
    assert_eq!(slow, "failed to start", "2.5 seconds exceeds the deadline");
    assert!(!interpreted, "plain text was interpreted as a shell script");
    assert_eq!(text, "failed to start");
    assert_eq!(dot, "operational");
    assert_eq!(empty, dot);
}
