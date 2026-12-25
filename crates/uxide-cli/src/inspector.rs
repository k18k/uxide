//! `uxide run --inspect`: a page on this computer that shows the elements and
//! signals of the running app.

use std::io::ErrorKind;
use std::net::{TcpListener, TcpStream};
use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::Value;

use crate::{test, web};

const PAGE: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/templates/inspector.html"));

/// What the app has said last, and what the page wants from it.
#[derive(Default)]
struct Talk {
    state: Vec<u8>,
    order: Value,
}

/// Where the app reports to. An app from an earlier run may still talk to the
/// same port, so each run has a place of its own.
pub fn place() -> String {
    format!("/app/{}", std::process::id())
}

/// Starts the page on a free port and returns the port.
pub fn start(open: bool) -> Result<u16, String> {
    // The same one each time if possible, so that an open page goes on.
    let listener = (9100..9110)
        .find_map(|port| match TcpListener::bind(("127.0.0.1", port)) {
            Err(error) if error.kind() == ErrorKind::AddrInUse => None,
            result => Some(result),
        })
        .unwrap_or_else(|| TcpListener::bind(("127.0.0.1", 0)))
        .map_err(|error| format!("could not start the inspector: {error}"))?;
    let port = listener.local_addr().map_err(|error| error.to_string())?.port();
    let talk = Arc::new(Mutex::new(Talk::default()));
    std::thread::spawn(move || {
        for connection in listener.incoming().flatten() {
            let talk = talk.clone();
            std::thread::spawn(move || serve(connection, &talk));
        }
    });
    let address = format!("http://localhost:{port}");
    println!("Inspector: {address}");
    if open && std::env::var("BROWSER").as_deref() != Ok("none") {
        let _ = Command::new("open").arg(&address).status();
    }
    Ok(port)
}

/// The origin of a page on this computer: an app in a browser may read the
/// answers, a page from elsewhere may not.
fn own_origin(head: &str) -> Option<&str> {
    let origin = head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("origin").then(|| value.trim())
    })?;
    ["http://localhost:", "http://127.0.0.1:"].iter().any(|own| origin.starts_with(own)).then_some(origin)
}

fn serve(mut connection: TcpStream, talk: &Mutex<Talk>) {
    let Some((head, body)) = test::read(&mut connection) else {
        return;
    };
    let mut talk = talk.lock().unwrap_or_else(PoisonError::into_inner);
    let json = "application/json";
    let own = place();
    let answer = match head.split_whitespace().nth(1).unwrap_or("/") {
        path if path == own => {
            talk.state = body;
            let order = std::mem::take(&mut talk.order).to_string().into_bytes();
            let kind = match own_origin(&head) {
                Some(origin) => format!("{json}\r\nAccess-Control-Allow-Origin: {origin}"),
                None => json.to_string(),
            };
            drop(talk);
            return web::answer(&mut connection, "200 OK", &kind, &order);
        }
        "/order" => {
            talk.order = serde_json::from_slice(&body).unwrap_or_default();
            ("200 OK", json, b"{}".to_vec())
        }
        "/state" => ("200 OK", json, talk.state.clone()),
        "/" => ("200 OK", "text/html; charset=utf-8", PAGE.as_bytes().to_vec()),
        _ => ("404 Not Found", "text/plain", b"Not found".to_vec()),
    };
    // A slow reader must not keep the app waiting.
    drop(talk);
    web::answer(&mut connection, answer.0, answer.1, &answer.2);
}
