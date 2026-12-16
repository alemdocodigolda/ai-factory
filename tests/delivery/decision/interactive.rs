use super::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    process::{Child, Stdio},
    time::Duration,
};

struct Live {
    child: Child,
    host: String,
    path: String,
}

impl Drop for Live {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}

impl Live {
    fn open(p: &Fixture, lang: &str) -> Self {
        let _ = p.panel(lang);
        let mut child = p
            .command(env!("CARGO_BIN_EXE_factory"))
            .env("PATH", p.0.join("sentinels"))
            .args(["board", "--project", ".", "--lang", lang, "--interactive"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut url = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut url)
            .unwrap();
        let Some((host, key)) = url
            .trim()
            .strip_prefix("http://")
            .and_then(|u| u.split_once('/'))
        else {
            let _ = child.wait();
            panic!("interactive board did not start");
        };
        assert!(host.starts_with("127.0.0.1:"));
        assert_eq!(key.len(), 64);
        assert!(key.bytes().all(|c| c.is_ascii_hexdigit()));
        Self {
            child,
            host: host.into(),
            path: format!("/{key}"),
        }
    }

    fn send(&self, method: &str, headers: &str) -> String {
        let mut stream = TcpStream::connect(&self.host).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(8)))
            .unwrap();
        write!(
            stream,
            "{method} {} HTTP/1.1\r\nHost: {}\r\n{headers}\r\n",
            self.path, self.host
        )
        .unwrap();
        let mut out = String::new();
        stream.read_to_string(&mut out).unwrap();
        out
    }

    fn page(&self) -> String {
        let text = self.send("GET", "");
        assert!(text.starts_with("HTTP/1.1 200 "));
        assert!(text.contains("Cache-Control: no-store"));
        assert!(text.contains("Referrer-Policy: no-referrer"));
        assert!(!text.contains(&self.path));
        text.split_once("\r\n\r\n").unwrap().1.into()
    }

    fn confirm(&self, decision: &str) -> String {
        self.send(
            "POST",
            &format!(
                "Origin: http://{}\r\nX-Factory-Review: {decision}\r\n",
                self.host
            ),
        )
    }
}

fn action(page: &str, choice: &str) -> String {
    let cmd = request(page, choice);
    format!(
        "{RUN} {choice} {}",
        cmd.split_ascii_whitespace().next_back().unwrap()
    )
}

#[test]
fn interactive_records_one_local_choice_and_refreshes_the_two_views() {
    for (lang, choice, label) in [
        ("en", "approve", "Approved"),
        ("pt", "decline", "Recusada"),
        ("pt", "changes", "Alterações pedidas"),
    ] {
        let p = Fixture::new();
        let run = p.0.join(".factory").join(RUN);
        let refs = p.git(&["show-ref"]);
        let html = p.panel(lang);
        assert!(!html.contains("X-Factory-Review"));
        let live = Live::open(&p, lang);
        let page = live.page();
        assert_eq!(page, live.page());
        assert!(page.contains("X-Factory-Review"));
        assert!(page.contains("data-gate=\"proposal\""));
        assert!(!run.join("decision.txt").exists());
        let payload = action(&page, choice);
        assert_eq!(payload, action(&html, choice));
        let answers = std::thread::scope(|s| {
            let other = s.spawn(|| live.confirm(&payload));
            [live.confirm(&payload), other.join().unwrap()]
        });
        assert_eq!(
            answers
                .iter()
                .filter(|s| s.starts_with("HTTP/1.1 204 "))
                .count(),
            1
        );
        assert_eq!(
            answers
                .iter()
                .filter(|s| s.starts_with("HTTP/1.1 409 "))
                .count(),
            1
        );
        let date = fs::read(run.join("decision-time.tsv")).unwrap();
        assert!(!p.offline(&request(&html, choice)).status.success());
        assert!(live.confirm(&payload).starts_with("HTTP/1.1 409 "));
        let after = live.page();
        assert!(after.contains(&format!("class=\"status\">{label}</span>")));
        assert!(!after.contains("data-gate=\"proposal\""));
        assert_eq!(after, live.page());
        assert_eq!(date, fs::read(run.join("decision-time.tsv")).unwrap());
        assert_eq!(refs, p.git(&["show-ref"]));
        for file in ["unexpected", "push", "pr", "refs"] {
            assert!(!p.0.join(file).exists());
        }
    }
}

#[test]
fn interactive_refuses_foreign_sessions_and_invalid_or_changed_evidence() {
    let p = Fixture::new();
    let run = p.0.join(".factory").join(RUN);
    let mut live = Live::open(&p, "en");
    let page = live.page();
    let valid = action(&page, "approve");
    let origin = format!("Origin: http://{}\r\n", live.host);
    let header = format!("X-Factory-Review: {valid}\r\n");
    for extra in [
        header.clone(),
        origin.clone(),
        format!("Origin: null\r\n{header}"),
        format!("Origin: https://other.example\r\n{header}"),
        format!("{origin}{origin}{header}"),
        format!("{origin}Host: other.example\r\n{header}"),
        format!("{origin}{header}{header}"),
        format!("{origin}Content-Length: 1\r\n{header}"),
        format!("{origin}Transfer-Encoding: chunked\r\n{header}"),
    ] {
        assert!(live.send("POST", &extra).starts_with("HTTP/1.1 403 "));
    }
    let second = Live::open(&p, "pt");
    assert_ne!(live.path, second.path);
    live.path = second.path.clone();
    assert!(live.send("GET", "").starts_with("HTTP/1.1 403 "));
    assert!(live.confirm(&valid).starts_with("HTTP/1.1 403 "));
    for bad in [
        valid.replace("approve", "accept"),
        valid.replace("approve", "decline"),
        valid.replace(RUN, "factory.Example124"),
        format!("{valid} extra"),
    ] {
        assert!(second.confirm(&bad).starts_with("HTTP/1.1 409 "));
    }
    for file in ["report.txt", "change.patch", "candidate/src/a.mjs"] {
        let path = run.join(file);
        let original = fs::read_to_string(&path).unwrap();
        fs::write(&path, format!("{original}\n")).unwrap();
        assert!(second.confirm(&valid).starts_with("HTTP/1.1 409 "));
        assert!(!p.offline(&request(&page, "approve")).status.success());
        fs::write(path, original).unwrap();
    }
    let other = Fixture::new();
    assert!(
        Live::open(&other, "en")
            .confirm(&valid)
            .starts_with("HTTP/1.1 409 ")
    );
    assert!(
        !other
            .0
            .join(".factory")
            .join(RUN)
            .join("decision.txt")
            .exists()
    );
    fs::write(run.join("delivery.tsv"), "broken\n").unwrap();
    assert!(second.confirm(&valid).starts_with("HTTP/1.1 409 "));
    assert!(!run.join("decision.txt").exists());
    assert!(!p.0.join("unexpected").exists());
}

#[test]
fn interactive_cannot_be_combined_with_watch_or_a_single_attempt() {
    let p = Fixture::new();
    for flags in [
        "--watch --interactive",
        "--interactive --watch",
        "--run factory.Example123 --interactive",
    ] {
        assert_eq!(
            p.offline(&format!("board --project . {flags}"))
                .status
                .code(),
            Some(2)
        );
    }
}

#[test]
fn interactive_rechecks_the_current_attempt_and_stops_with_the_session() {
    let p = Fixture::new();
    let dir = p.0.join(".factory");
    let run = dir.join(RUN);
    let live = Live::open(&p, "pt");
    let old = action(&live.page(), "approve");
    let newer = dir.join("factory.Example124");
    fs::create_dir(&newer).unwrap();
    fs::copy(run.join("report.txt"), newer.join("report.txt")).unwrap();
    fs::File::open(run.join("report.txt"))
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH)
        .unwrap();
    assert!(live.confirm(&old).starts_with("HTTP/1.1 409 "));
    assert!(!run.join("decision.txt").exists());
    assert!(!newer.join("decision.txt").exists());
    assert!(live.send("PUT", "").starts_with("HTTP/1.1 403 "));
    assert!(
        live.send("GET", "bad header: text\r\n")
            .starts_with("HTTP/1.1 403 ")
    );
    let mut broken = TcpStream::connect(&live.host).unwrap();
    broken.write_all(b"GET / HTTP/1.1\r\n").unwrap();
    broken.shutdown(std::net::Shutdown::Write).unwrap();
    broken
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    // An interrupted header must release the only reader before the 3 s deadline.
    assert_eq!(broken.read(&mut [0]).unwrap(), 0);
    drop(broken);
    assert!(live.page().contains("factory.Example124"));
    let host = live.host.clone();
    drop(live);
    assert!(TcpStream::connect(host).is_err());
}

#[path = "interactive/preparation.rs"]
mod preparation;
