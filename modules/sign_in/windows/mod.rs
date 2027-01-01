//! Signing in with the user's own browser, as <https://www.rfc-editor.org/rfc/rfc8252> wants it. The
//! page comes back to a small server in the app (`http://127.0.0.1/…`) or as a link of the app.

use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use uxv::{Json, json};

use crate::module::Reply;
use crate::platform::platform;
use crate::router::encode;
use crate::windows::bindings::{
    BCRYPT_SHA256_ALG_HANDLE, BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom, BCryptHash,
};
use crate::windows::{dialogs, from_afar, links};

type Answer = Reply<Result<Json<'static>, String>>;

/// One that waits for the browser. The server and the dialog go with it.
struct Waiting {
    dialog: u64,
    /// It listens for as long as this is there.
    _server: Option<Server>,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        links::wait_for(None);
        dialogs::take_back(self.dialog);
    }
}

thread_local! {
    static WAITING: RefCell<Option<(Waiting, Answer)>> = const { RefCell::new(None) };
}

fn end(answer: Result<Json<'static>, String>) {
    let Some((waiting, reply)) = WAITING.take() else { return };
    drop(waiting);
    crate::windows::come_to_front();
    reply(answer);
}

/// Base64 that fits into an address.
fn text(bytes: &[u8]) -> String {
    crate::bytes::base64(bytes).replace('+', "-").replace('/', "_").replace('=', "")
}

fn random() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    // SAFETY: the place has the size given with it, and null stands for the generator of the system.
    let status = unsafe {
        let size = bytes.len() as u32;
        BCryptGenRandom(std::ptr::null_mut(), bytes.as_mut_ptr(), size, BCRYPT_USE_SYSTEM_PREFERRED_RNG as u32)
    };
    if status.0 < 0 { Err("Windows gave no random numbers".to_string()) } else { Ok(text(&bytes)) }
}

fn sha256(bytes: &[u8]) -> Result<[u8; 32], String> {
    let mut hash = [0u8; 32];
    // SAFETY: Windows reads as many bytes as there are, and writes 32, which this hash has.
    let status = unsafe {
        let (from, size) = (bytes.as_ptr().cast_mut(), bytes.len() as u32);
        BCryptHash(BCRYPT_SHA256_ALG_HANDLE, std::ptr::null_mut(), 0, from, size, hash.as_mut_ptr(), 32)
    };
    if status.0 < 0 { Err("no SHA-256 here".to_string()) } else { Ok(hash) }
}

/// Listens until it is dropped.
struct Server {
    port: u16,
    host: String,
    ends: Arc<AtomicBool>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.ends.store(true, Ordering::Release);
        // The thread waits for somebody.
        if let Ok(mut addresses) = std::net::ToSocketAddrs::to_socket_addrs(&(self.host.as_str(), self.port)) {
            let _ = addresses.next().map(|address| TcpStream::connect_timeout(&address, Duration::from_millis(100)));
        }
    }
}

/// The host, the port and the path of an address.
fn parts(address: &str) -> (String, u16, String) {
    let rest = address.trim_start_matches("http://");
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let (name, port) = match host.rsplit_once(':') {
        Some((name, port)) if !port.contains(']') => (name, port.parse().unwrap_or(0)),
        _ => (host, 0),
    };
    (name.to_string(), port, path.to_string())
}

/// Listens at the port of the address, or at a free one if it names none, and gives the address
/// with it.
fn listen(redirect: &str, came: impl Fn(String) + Send + 'static) -> Result<(Server, String), String> {
    let (name, port, path) = parts(redirect);
    let host = if name.starts_with('[') { "::1" } else { "127.0.0.1" }.to_string();
    let listener = TcpListener::bind((host.as_str(), port)).map_err(|error| error.to_string())?;
    let port = listener.local_addr().map_err(|error| error.to_string())?.port();
    let (ends, own) = (Arc::new(AtomicBool::new(false)), format!("http://{name}:{port}{path}"));
    let (is_over, here) = (ends.clone(), own.clone());
    std::thread::spawn(move || {
        for browser in listener.incoming().flatten() {
            if is_over.load(Ordering::Acquire) {
                break;
            }
            if let Some(query) = answer(browser, &path) {
                came(format!("{here}?{query}"));
            }
        }
    });
    Ok((Server { port, host, ends }, own))
}

/// Shows the browser that it has worked, and gives what stands behind the `?`.
fn answer(mut browser: TcpStream, path: &str) -> Option<String> {
    // A browser opens connections that it may use later.
    browser.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut head = Vec::new();
    let mut piece = [0u8; 4096];
    while !head.windows(4).any(|end| end == b"\r\n\r\n") && head.len() < 64 * 1024 {
        match browser.read(&mut piece) {
            Ok(size) if size > 0 => head.extend_from_slice(&piece[..size]),
            _ => return None,
        }
    }
    let head = String::from_utf8_lossy(&head);
    let asked = head.strip_prefix("GET ")?.split(' ').next()?;
    let (own, query) = asked.split_once('?').unwrap_or((asked, ""));
    // A browser asks for the icon of the page too.
    let is_it = own == path || (path.is_empty() && own == "/");
    let (status, page) = if is_it {
        let page = "<!doctype html><meta charset=utf-8><title>✓</title>\
                    <body style='font:40px system-ui;display:grid;place-items:center;height:90vh'>✓</body>";
        ("200 OK", page)
    } else {
        ("404 Not Found", "")
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        page.len()
    );
    let _ = browser.write_all(head.as_bytes()).and_then(|()| browser.write_all(page.as_bytes()));
    is_it.then(|| query.to_string())
}

pub(super) fn open(url: String, redirect: String, _fresh: bool, plain: bool, reply: Answer) {
    // The one before is given up.
    end(Ok(Json::Null));
    match begin(&url, redirect, plain) {
        Ok((address, waiting)) => {
            WAITING.set(Some((waiting, reply)));
            platform().open_url(&address);
        }
        Err(reason) => reply(Err(reason)),
    }
}

fn begin(url: &str, mut redirect: String, plain: bool) -> Result<(String, Waiting), String> {
    if redirect.is_empty() {
        return Err("say where the provider sends the user back to, such as `.redirect(\"notes://signed-in\")`".into());
    }
    let (state, verifier) = (random()?, random()?);
    let came = {
        let (state, verifier) = (state.clone(), verifier.clone());
        move |url: String, redirect: &str| {
            end(Ok(json!({ "url": url, "redirect": redirect, "state": state, "verifier": verifier })));
        }
    };
    let mut server = None;
    if ["http://127.0.0.1", "http://localhost", "http://[::1]"].iter().any(|own| redirect.starts_with(own)) {
        let own = Rc::new(RefCell::new(String::new()));
        let known = own.clone();
        let (made, address) = listen(&redirect, from_afar(move |url| came(url, &known.borrow())))?;
        own.replace(address.clone());
        (server, redirect) = (Some(made), address);
    } else {
        let own = redirect.clone();
        links::wait_for(Some((redirect.clone(), Rc::new(move |url| came(url, &own)))));
    }
    let challenge = text(&sha256(verifier.as_bytes())?);
    let more = format!(
        "&redirect_uri={}&state={state}&code_challenge={challenge}&code_challenge_method=S256",
        encode(&redirect)
    );
    let address = if plain { url.to_string() } else { format!("{url}{more}") };
    // Nobody can see that the user has closed the page, so they say it here.
    let dialog = dialogs::wait(None, || end(Ok(Json::Null)));
    Ok((address, Waiting { dialog, _server: server }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_of_an_address_on_this_computer_are_found() {
        assert_eq!(parts("http://127.0.0.1/back"), ("127.0.0.1".to_string(), 0, "/back".to_string()));
        assert_eq!(parts("http://localhost:8123"), ("localhost".to_string(), 8123, String::new()));
        assert_eq!(parts("http://[::1]/a"), ("[::1]".to_string(), 0, "/a".to_string()));
        assert_eq!(parts("http://[::1]:90/a"), ("[::1]".to_string(), 90, "/a".to_string()));
    }

    #[test]
    fn the_browser_comes_back_with_the_code() {
        let (sender, receiver) = std::sync::mpsc::channel();
        let (server, address) = listen("http://127.0.0.1/back", move |url| sender.send(url).unwrap()).unwrap();
        let mut browser = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        browser.write_all(b"GET /back?code=7&state=a HTTP/1.1\r\nHost: here\r\n\r\n").unwrap();
        let mut page = String::new();
        browser.read_to_string(&mut page).unwrap();
        assert!(page.starts_with("HTTP/1.1 200 OK"), "{page}");
        assert_eq!(receiver.recv().unwrap(), format!("{address}?code=7&state=a"));
    }

    #[test]
    fn the_hash_is_the_one_of_the_standard() {
        // The example of RFC 7636.
        let hash = sha256(b"dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").unwrap();
        assert_eq!(text(&hash), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }
}
