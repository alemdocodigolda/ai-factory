use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    process::{Child, Stdio},
    time::Duration,
};

pub struct Live {
    child: Child,
    pub host: String,
    pub path: String,
}

impl Drop for Live {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}

impl Live {
    pub fn start(cmd: &mut std::process::Command, lang: &str) -> Self {
        let mut child = cmd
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

    pub fn send(&self, method: &str, headers: &str) -> String {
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

    pub fn page(&self) -> String {
        let text = self.send("GET", "");
        assert!(text.starts_with("HTTP/1.1 200 "));
        assert!(text.contains("Cache-Control: no-store"));
        assert!(text.contains("Referrer-Policy: no-referrer"));
        assert!(!text.contains(&self.path));
        text.split_once("\r\n\r\n").unwrap().1.into()
    }

    pub fn confirm(&self, decision: &str) -> String {
        self.send(
            "POST",
            &format!(
                "Origin: http://{}\r\nX-Factory-Review: {decision}\r\n",
                self.host
            ),
        )
    }
}
