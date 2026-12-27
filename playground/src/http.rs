//! As much of HTTP as the playground needs.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Shutdown, TcpStream};
use std::process::{Command, Stdio};
use std::time::Duration;

/// More than anybody writes in a playground.
pub const LARGEST_CODE: usize = 64 * 1024;
const LARGEST_HEAD: u64 = 16 * 1024;

pub struct Request {
    pub method: String,
    /// Without what follows a question mark.
    pub path: String,
    pub body: Vec<u8>,
    /// The address a proxy has seen, the last one in X-Forwarded-For.
    pub forwarded: Option<IpAddr>,
    /// The browser can unpack gzip.
    pub gzip: bool,
}

pub struct Answer {
    status: u16,
    kind: &'static str,
    headers: &'static [(&'static str, &'static str)],
    body: Vec<u8>,
}

/// A name of one file or folder, which cannot lead out of the one it is in.
pub fn is_plain_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
}

impl Answer {
    /// A file whose address changes when it does.
    pub fn for_ever(kind: &'static str, body: Vec<u8>) -> Self {
        Answer { status: 200, kind, headers: &[("Cache-Control", "public, max-age=31536000, immutable")], body }
    }

    pub fn ok(kind: &'static str, body: &str) -> Self {
        Answer { status: 200, kind, headers: &[("Cache-Control", "max-age=3600")], body: body.into() }
    }

    pub fn json(body: &str) -> Self {
        Answer { kind: "application/json", ..Answer::text(200, body) }
    }

    pub fn text(status: u16, body: &str) -> Self {
        Answer {
            status,
            kind: "text/plain; charset=utf-8",
            headers: &[("Cache-Control", "no-store")],
            body: body.into(),
        }
    }

    /// Our own page, which runs only its own script and shows only built apps.
    pub fn page(body: &str) -> Self {
        const HEADERS: &[(&str, &str)] = &[
            (
                "Content-Security-Policy",
                "default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; \
                 font-src 'self' data:; worker-src 'self' blob:; connect-src 'self'; frame-src 'self'; base-uri 'none'; form-action 'none'",
            ),
            ("Cache-Control", "no-cache"),
        ];
        Answer { status: 200, kind: "text/html; charset=utf-8", headers: HEADERS, body: body.into() }
    }

    /// A file of an app that somebody wrote here. `sandbox` gives it an origin of
    /// its own, also when it is opened outside of our page. That origin may not
    /// load our files without the second header.
    pub fn of_a_stranger(kind: &'static str, body: Vec<u8>) -> Self {
        const HEADERS: &[(&str, &str)] = &[
            ("Content-Security-Policy", "sandbox allow-scripts allow-forms"),
            ("Access-Control-Allow-Origin", "*"),
            ("Cache-Control", "max-age=3600"),
            ("X-Robots-Tag", "noindex"),
        ];
        Answer { status: 200, kind, headers: HEADERS, body }
    }
}

fn read(connection: &TcpStream) -> Result<Request, u16> {
    let mut reader = BufReader::new(connection);
    let mut head = (&mut reader).take(LARGEST_HEAD);
    let mut line = String::new();
    let mut next = |line: &mut String| {
        line.clear();
        match head.read_line(line) {
            Ok(_) if line.ends_with('\n') => Ok(()),
            _ => Err(400_u16),
        }
    };
    next(&mut line)?;
    let mut words = line.split_whitespace();
    let (Some(method), Some(target)) = (words.next(), words.next()) else { return Err(400) };
    let path = target.split(['?', '#']).next().unwrap_or("/").to_string();
    let mut request = Request { method: method.to_string(), path, body: Vec::new(), forwarded: None, gzip: false };
    let mut length = 0_usize;
    loop {
        next(&mut line)?;
        let Some((name, value)) = line.trim_end().split_once(':') else { break };
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.parse().map_err(|_| 400_u16)?,
            "transfer-encoding" => return Err(411),
            "accept-encoding" => request.gzip = value.split(',').any(|one| one.trim() == "gzip"),
            "x-forwarded-for" => request.forwarded = value.rsplit(',').next().and_then(|last| last.trim().parse().ok()),
            _ => {}
        }
    }
    if length > LARGEST_CODE {
        return Err(413);
    }
    request.body = vec![0; length];
    reader.read_exact(&mut request.body).map_err(|_| 400_u16)?;
    Ok(request)
}

/// The same, smaller: the editor has 5 MB, and not every proxy compresses. The
/// standard library has no gzip, but every system has the command.
fn gzipped(kind: &str, body: &[u8]) -> Option<Vec<u8>> {
    let packed_already = kind.starts_with("image/png");
    if packed_already || body.len() < 2_000 {
        return None;
    }
    let mut gzip = Command::new("gzip");
    let mut gzip = gzip.args(["-c", "-5"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().ok()?;
    let (mut input, mut output) = (gzip.stdin.take()?, gzip.stdout.take()?);
    let mut packed = Vec::new();
    // Both at once: each side waits when nobody empties the other.
    let read = std::thread::scope(|scope| {
        scope.spawn(move || input.write_all(body));
        output.read_to_end(&mut packed)
    });
    (gzip.wait().ok()?.success() && read.is_ok()).then_some(packed)
}

/// Reads one request, answers it and closes the connection.
pub fn serve(mut connection: TcpStream, answer: impl FnOnce(&Request) -> Answer) {
    let _ = connection.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = connection.set_write_timeout(Some(Duration::from_secs(20)));
    let mut gzip = false;
    let mut answer = match read(&connection) {
        Ok(request) => {
            gzip = request.gzip;
            answer(&request)
        }
        Err(413) => Answer::text(413, "The code is too long for the playground."),
        Err(status) => Answer::text(status, "This is not a request the playground knows."),
    };
    let packed = if gzip { gzipped(answer.kind, &answer.body) } else { None };
    let encoding = if packed.is_some() { "Content-Encoding: gzip\r\n" } else { "" };
    answer.body = packed.unwrap_or(answer.body);
    let mut head = format!(
        "HTTP/1.1 {} -\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nVary: Accept-Encoding\r\n{encoding}",
        answer.status,
        answer.kind,
        answer.body.len()
    );
    for (name, value) in answer.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    let _ = connection.write_all(head.as_bytes()).and_then(|()| connection.write_all(&answer.body));
    // Closing with something unread would make the other side lose the answer.
    let _ = connection.shutdown(Shutdown::Write);
    let _ = connection.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = std::io::copy(&mut connection.take(4 * LARGEST_CODE as u64), &mut std::io::sink());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn ask(text: &str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        client.write_all(text.as_bytes()).unwrap();
        client.shutdown(std::net::Shutdown::Write).unwrap();
        serve(listener.accept().unwrap().0, |request| {
            let body = String::from_utf8_lossy(&request.body);
            Answer::text(200, &format!("{} {} {body} {:?}", request.method, request.path, request.forwarded))
        });
        let mut answer = String::new();
        client.read_to_string(&mut answer).unwrap();
        answer
    }

    #[test]
    fn a_request_is_read_with_its_body() {
        let answer =
            ask("POST /build?x=1 HTTP/1.1\r\nContent-Length: 4\r\nX-Forwarded-For: 9.9.9.9, 1.2.3.4\r\n\r\ncode");
        assert!(answer.ends_with("POST /build code Some(1.2.3.4)"), "{answer}");
    }

    #[test]
    fn a_long_answer_is_packed_and_a_short_one_is_not() {
        let long = "uxide ".repeat(100_000);
        let packed = gzipped("text/plain", long.as_bytes()).unwrap();
        assert!(packed.starts_with(&[0x1f, 0x8b]) && packed.len() < long.len() / 50);
        assert!(gzipped("text/plain", b"short").is_none());
        assert!(!ask("GET / HTTP/1.1\r\nAccept-Encoding: br, gzip\r\n\r\n").contains("Content-Encoding"));
    }

    #[test]
    fn code_that_is_too_long_is_refused_before_it_is_read() {
        assert!(ask("POST /build HTTP/1.1\r\nContent-Length: 99999999\r\n\r\n").starts_with("HTTP/1.1 413"));
    }

    #[test]
    fn a_head_without_an_end_is_refused() {
        let long = format!("GET / HTTP/1.1\r\nX: {}", "x".repeat(20_000));
        assert!(ask(&long).starts_with("HTTP/1.1 400"));
    }
}
