use super::{decision, inbox, report};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    time::{Duration, Instant},
};

enum Request<'a> {
    View,
    Confirm(&'a str),
}

// One header-only request per connection. Never interpret a URL as a file path.
fn header(line: &str) -> Option<(String, &str)> {
    let (key, value) = line.split_once(':')?;
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return None;
    }
    Some((key.to_ascii_lowercase(), value.trim()))
}

fn headers<'a>(text: &'a str, host: &str) -> Option<BTreeMap<String, &'a str>> {
    let mut fields = BTreeMap::new();
    for line in text.split("\r\n").skip(1) {
        let (name, value) = header(line)?;
        if fields.insert(name, value).is_some() {
            return None;
        }
    }
    if fields.get("host")? != &host
        || fields.contains_key("transfer-encoding")
        || fields.get("content-length").is_some_and(|s| *s != "0")
    {
        return None;
    }
    Some(fields)
}

fn request<'a>(head: &'a str, host: &str, path: &str) -> Option<Request<'a>> {
    let fields = headers(head, host)?;
    let line = head.lines().next()?;
    if line == format!("GET {path} HTTP/1.1") {
        return Some(Request::View);
    }
    if line != format!("POST {path} HTTP/1.1") || *fields.get("origin")? != format!("http://{host}")
    {
        return None;
    }
    Some(Request::Confirm(fields.get("x-factory-review")?))
}

fn confirm(root: &Path, payload: &str) -> bool {
    let parts: Vec<_> = payload.split(' ').collect();
    // A newer attempt or plan may have replaced the card since this page was opened.
    let mut metrics = super::metrics::Summary::default();
    let mut board = report::tasks(root, None, &mut metrics);
    if let [id, "plan" | "qa", _, _] = parts.as_slice() {
        metrics.history.reviews(root, &mut board, true);
        return metrics.history.confirm(root, id, payload).is_ok();
    }
    let [id, choice, proof] = parts.as_slice() else {
        return false;
    };
    let Some(gate) = board.gates.values().find(|gate| gate.id == *id) else {
        return false;
    };
    match &gate.kind {
        inbox::Kind::Proposal => decision::save(root, id, choice, proof).is_ok(),
        inbox::Kind::Question(_, Some(options)) => options.save(root, id, choice, proof).is_ok(),
        _ => false,
    }
}

fn read_head(mut stream: &TcpStream) -> io::Result<String> {
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut buffer = [0; 8192];
    let mut used = 0;
    loop {
        stream.set_read_timeout(Some(deadline.saturating_duration_since(Instant::now())))?;
        let n = stream.read(&mut buffer[used..])?;
        if n == 0 {
            return Err(io::Error::other("Pedido incompleto"));
        }
        used += n;
        if let Some(head) = buffer[..used].strip_suffix(b"\r\n\r\n") {
            return String::from_utf8(head.to_vec()).map_err(io::Error::other);
        }
    }
}

fn respond(
    mut stream: TcpStream,
    root: &Path,
    host: &str,
    path: &str,
    page: &impl Fn(&str) -> String,
) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let head = read_head(&stream)?;
    let (status, body) = match request(&head, host, path) {
        Some(Request::View) => ("200 OK", page(host)),
        Some(Request::Confirm(value)) if confirm(root, value) => ("204 No Content", String::new()),
        Some(Request::Confirm(_)) => ("409 Conflict", String::new()),
        None => ("403 Forbidden", String::new()),
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nConnection: close\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: frame-ancestors 'none'\r\nX-Content-Type-Options: nosniff\r\nContent-Type: text/html; charset=utf-8\r\n\r\n{body}"
    )
}

fn session() -> io::Result<(TcpListener, String, String)> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    listener.set_nonblocking(true)?;
    let host = listener.local_addr()?.to_string();
    let mut secret = [0; 32];
    File::open("/dev/urandom")?.read_exact(&mut secret)?;
    let path = format!("/{}", super::super::project::sha256(&secret)?);
    Ok((listener, host, path))
}

pub(super) fn serve(root: &Path, page: impl Fn(&str) -> String) -> io::Result<()> {
    let (listener, host, path) = session()?;
    let input = super::stop_on_enter();
    writeln!(io::stdout(), "http://{host}{path}")?;
    io::stdout().flush()?;
    // Serialise confirmations. The CLI and other sessions share the same exclusive writer.
    while input.try_recv().is_err() {
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = respond(stream, root, &host, &path, &page);
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(40))
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
