//! What is no procedure: large files, a web socket, and a page that signs everybody in.
//!
//! Nothing that comes here is kept.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use hyper::body::{Body, Bytes, Frame, Incoming, SizeHint};
use hyper::header::{self, HeaderValue};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use kitchen_sink::api::context::TOKEN;
use tokio::net::{TcpListener, TcpStream};

mod line;
mod socket;

use line::{Clock, Line};

const DOWNLOAD: u64 = 10_000_000;
const MOST_UPLOADED: u64 = 50_000_000;
/// More at once than any test needs, and little enough for a small server.
const MOST_CONNECTIONS: usize = 400;

/// With `uxide run web --phone` a phone in the network has to reach it, too.
pub fn address(host: &str) -> SocketAddr {
    let is_open = host != "127.0.0.1" || std::env::var("UXIDE_RUN").is_ok_and(|way| way == "phone");
    (if is_open { [0, 0, 0, 0] } else { [127, 0, 0, 1] }, 8794).into()
}

pub fn run(address: SocketAddr) -> std::io::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
    runtime.block_on(async {
        let listener = TcpListener::bind(address).await?;
        let places = std::sync::Arc::new(tokio::sync::Semaphore::new(MOST_CONNECTIONS));
        loop {
            // A failure to accept one is no reason to end: the next may work.
            let Ok((stream, _)) = listener.accept().await else {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            };
            if let Ok(place) = places.clone().try_acquire_owned() {
                tokio::spawn(async move {
                    connection(stream).await;
                    drop(place);
                });
            }
        }
    })
}

async fn connection(stream: TcpStream) {
    let _ = stream.set_nodelay(true);
    let mut settings = http1::Builder::new();
    settings.timer(Clock).header_read_timeout(Duration::from_secs(30));
    let answer = service_fn(async |asked| Ok::<_, Infallible>(answer(asked).await));
    // Somebody who goes away is no news.
    let _ = settings.serve_connection(Line(stream), answer).with_upgrades().await;
}

async fn answer(asked: Request<Incoming>) -> Response<Out> {
    let (method, path) = (asked.method().clone(), asked.uri().path().to_string());
    let mut response = match (&method, path.as_str()) {
        (&Method::OPTIONS, _) => text(StatusCode::NO_CONTENT, ""),
        (_, "/socket") => socket::accept(asked),
        (&Method::GET, "/files/download") => download(),
        (&Method::PUT | &Method::POST, "/files/upload") => upload(asked).await,
        (&Method::GET, "/files/slow") => {
            tokio::time::sleep(Duration::from_secs(20)).await;
            text(StatusCode::OK, "Nobody has stopped this")
        }
        (&Method::GET, "/oauth/authorize") => authorize(asked.uri().query().unwrap_or_default()),
        (&Method::POST, "/oauth/token") => token(),
        (&Method::GET, "/health") => text(StatusCode::OK, "ok"),
        _ => text(StatusCode::NOT_FOUND, "There is nothing here"),
    };
    let headers = response.headers_mut();
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    headers.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("*"));
    headers.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET, POST, PUT"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    response
}

fn text(status: StatusCode, text: &str) -> Response<Out> {
    typed(status, "text/plain; charset=utf-8", text.to_string())
}

fn typed(status: StatusCode, kind: &'static str, body: String) -> Response<Out> {
    let mut response = Response::new(Out::Text(Some(body.into())));
    *response.status_mut() = status;
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    response
}

/// Zeros, made while they are sent.
fn download() -> Response<Out> {
    let mut response = Response::new(Out::Zeros(DOWNLOAD));
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
    response
}

/// Counts what comes, and forgets it.
async fn upload(asked: Request<Incoming>) -> Response<Out> {
    let mut body = asked.into_body();
    let mut size = 0;
    let all = async {
        while let Some(part) = std::future::poll_fn(|context| Pin::new(&mut body).poll_frame(context)).await {
            size += part.ok()?.data_ref().map_or(0, |data| data.len() as u64);
            if size > MOST_UPLOADED {
                return None;
            }
        }
        Some(())
    };
    match tokio::time::timeout(Duration::from_secs(300), all).await {
        Ok(Some(())) => typed(StatusCode::OK, "application/json", format!("{{\"bytes\":{size}}}")),
        _ => text(StatusCode::PAYLOAD_TOO_LARGE, "Too large, or too slow"),
    }
}

/// A page with one button, as a provider of accounts has it. It leads back to this app and nowhere else:
/// otherwise anybody could make links with our name that end at theirs.
fn authorize(query: &str) -> Response<Out> {
    let value = |name: &str| {
        let pairs = query.split('&').filter_map(|pair| pair.split_once('='));
        pairs.into_iter().find(|(own, _)| *own == name).map(|(_, value)| value)
    };
    let back = value("redirect_uri").and_then(decoded).unwrap_or_default();
    let is_ours = ["kitchensink://", "https://kitchen-sink.uxide.dev/", "http://localhost:", "http://127.0.0.1:"];
    // What the browser sends is encoded already, and nothing else may get into the page.
    let state = value("state").unwrap_or_default();
    let is_plain = |text: &str| text.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-._~%:/?=".contains(&byte));
    if !is_ours.iter().any(|start| back.starts_with(start)) || !is_plain(&back) || !is_plain(state) {
        return text(StatusCode::BAD_REQUEST, "This page leads back to the kitchen sink only");
    }
    let joint = if back.contains('?') { '&' } else { '?' };
    let page = format!(
        "<!doctype html><meta name=viewport content='width=device-width'><title>Sign in</title>\
         <body style='font:18px system-ui;margin:3em auto;max-width:22em;padding:0 1em'>\
         <h1>Kitchen sink</h1><p>This page plays a provider of accounts. It asks for nothing and keeps nothing.</p>\
         <p><a href='{back}{joint}code=guest&amp;state={state}'>Sign in as a guest</a></p>"
    );
    typed(StatusCode::OK, "text/html; charset=utf-8", page)
}

fn token() -> Response<Out> {
    let body = format!(
        "{{\"access_token\":\"{TOKEN}\",\"token_type\":\"Bearer\",\"expires_in\":3600,\"refresh_token\":\"{TOKEN}\"}}"
    );
    typed(StatusCode::OK, "application/json", body)
}

/// `%3A` is a colon. `None` for what is no text.
fn decoded(text: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = text.as_bytes();
    while let Some((first, after)) = rest.split_first() {
        rest = after;
        if *first != b'%' {
            bytes.push(*first);
            continue;
        }
        let (code, after) = rest.split_at_checked(2)?;
        bytes.push(u8::from_str_radix(std::str::from_utf8(code).ok()?, 16).ok()?);
        rest = after;
    }
    String::from_utf8(bytes).ok()
}

/// The body of an answer.
pub enum Out {
    Text(Option<Bytes>),
    Zeros(u64),
}

impl Body for Out {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        static ZEROS: [u8; 16_384] = [0; 16_384];
        let part = match &mut *self {
            Out::Text(text) => text.take().filter(|text| !text.is_empty()),
            Out::Zeros(0) => None,
            Out::Zeros(left) => {
                let size = (*left).min(ZEROS.len() as u64);
                *left -= size;
                Some(Bytes::from_static(&ZEROS[..size as usize]))
            }
        };
        Poll::Ready(part.map(|part| Ok(Frame::data(part))))
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(match self {
            Out::Text(text) => text.as_ref().map_or(0, |text| text.len() as u64),
            Out::Zeros(left) => *left,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signing_in_leads_back_to_the_app_and_nowhere_else() {
        let status = |back: &str| authorize(&format!("redirect_uri={back}&state=abc")).status();
        assert_eq!(status("kitchensink%3A%2F%2Fsigned-in"), 200);
        assert_eq!(status("https%3A%2F%2Fkitchen-sink.uxide.dev%2F"), 200);
        assert_eq!(status("https%3A%2F%2Fexample.com%2F"), 400);
        assert_eq!(status("https%3A%2F%2Fkitchen-sink.uxide.dev.example.com%2F"), 400);
        assert_eq!(status("kitchensink%3A%2F%2F%27%3E%3Cscript%3E"), 400, "nothing gets into the page");
    }
}
