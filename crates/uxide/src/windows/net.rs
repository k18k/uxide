//! Requests, with the HTTP client of Windows. It knows the proxies and the certificates of the
//! system, and keeps pictures on the disk as long as their server allows.

use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use windows_core::{Array, PCWSTR};

use super::bindings::{
    CryptographicBuffer, HttpBaseProtocolFilter, HttpBufferContent, HttpCacheReadBehavior, HttpCacheWriteBehavior,
    HttpClient, HttpMethod, HttpProgress, HttpRequestMessage, HttpResponseMessage, IHttpContent, IHttpFilter, Uri,
};
use super::{base, storage};
use crate::platform::{HttpDone, Request, Response, guard};
use crate::tasks::background;

type Sending = windows_future::IAsyncOperationWithProgress<HttpResponseMessage, HttpProgress>;

thread_local! {
    static CLIENT: OnceCell<HttpClient> = const { OnceCell::new() };
    static KEEPING: OnceCell<HttpClient> = const { OnceCell::new() };
}

/// Where the addresses of pictures are kept, one in each line, to forget them later.
const KNOWN: &str = "pictures.txt";

fn client(keeps: bool) -> windows_core::Result<HttpClient> {
    let make = || {
        let filter = HttpBaseProtocolFilter::new()?;
        // The app asks for a password, and not a window of the system.
        filter.SetAllowUI(false)?;
        let cache = filter.CacheControl()?;
        if !keeps {
            cache.SetReadBehavior(HttpCacheReadBehavior::NoCache)?;
            cache.SetWriteBehavior(HttpCacheWriteBehavior::NoCache)?;
        }
        HttpClient::Create(&base::<IHttpFilter>(&filter))
    };
    (if keeps { &KEEPING } else { &CLIENT }).with(|cell| {
        if cell.get().is_none() {
            let _ = cell.set(make()?);
        }
        Ok(cell.get().expect("it was set a line above").clone())
    })
}

/// An address of a file from its path.
pub(super) fn address_of(path: &std::path::Path) -> String {
    let mut address = "file:///".to_string();
    for byte in path.to_string_lossy().replace('\\', "/").bytes() {
        if byte.is_ascii_alphanumeric() || b"/:-_.~".contains(&byte) {
            address.push(byte.into());
        } else {
            address.push_str(&format!("%{byte:02X}"));
        }
    }
    address
}

/// The file at an address.
fn file_at(address: &str) -> PathBuf {
    let path = address.trim_start_matches("file:").trim_start_matches('/').as_bytes();
    let mut bytes = Vec::new();
    let mut at = 0;
    while let Some(byte) = path.get(at) {
        let code = path.get(at + 1..at + 3).filter(|_| *byte == b'%');
        let code = code.and_then(|code| u8::from_str_radix(std::str::from_utf8(code).ok()?, 16).ok());
        bytes.push(code.unwrap_or(*byte));
        at += if code.is_some() { 3 } else { 1 };
    }
    PathBuf::from(String::from_utf8_lossy(&bytes).into_owned())
}

/// Sends a request. The returned function closes the connection, and then nobody hears of it.
pub(super) fn send(request: Request, done: HttpDone) -> impl Fn() + 'static {
    start(request, false, done)
}

/// Like [`send`], for a picture.
pub(super) fn send_kept(request: Request, done: HttpDone) -> impl Fn() + 'static {
    start(request, true, done)
}

fn start(request: Request, keeps: bool, done: HttpDone) -> impl Fn() + 'static {
    let sending: Rc<RefCell<Option<Sending>>> = Rc::default();
    let is_stopped = Rc::new(Cell::new(false));
    let (own, stopped) = (sending.clone(), is_stopped.clone());
    crate::tasks::start(async move {
        let answer = if request.url.starts_with("file:") {
            // Files that ship with the app, and those that the user has picked.
            let path = file_at(&request.url);
            background(move || match std::fs::read(&path) {
                Ok(contents) => Ok(Response::new(200).with_body(contents)),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Response::new(404)),
                Err(error) => Err(error.to_string()),
            })
            .await
        } else {
            ask(request, keeps, &own).await.map_err(|error| words_of(&error))
        };
        if stopped.get() {
            return;
        }
        guard(|| done(answer));
    });
    move || {
        is_stopped.set(true);
        if let Some(sending) = sending.take() {
            let _ = sending.Cancel();
        }
    }
}

fn words_of(error: &windows_core::Error) -> String {
    let words = error.message();
    // Some errors of the network have only a number.
    if words.trim().is_empty() { format!("the request failed ({:?})", error.code()) } else { words.trim().to_string() }
}

async fn ask(request: Request, keeps: bool, sending: &RefCell<Option<Sending>>) -> windows_core::Result<Response> {
    let Request { method, url, headers, body } = request;
    if keeps {
        remember(&url);
    }
    let message = HttpRequestMessage::Create(&HttpMethod::Create(&method)?, &Uri::CreateUri(&url)?)?;
    if let Some(body) = body {
        let content = HttpBufferContent::CreateFromBuffer(&CryptographicBuffer::CreateFromByteArray(&body)?)?;
        message.SetContent(&base::<IHttpContent>(&content))?;
    }
    for (name, value) in &headers {
        // WinRT keeps those that describe the body in another place.
        if name.to_ascii_lowercase().starts_with("content-") {
            if let Ok(content) = message.Content() {
                content.Headers()?.TryAppendWithoutValidation(name, value)?;
            }
        } else {
            message.Headers()?.TryAppendWithoutValidation(name, value)?;
        }
    }
    let operation = client(keeps)?.SendRequestAsync(&message)?;
    sending.replace(Some(operation.clone()));
    let answer = operation.await?;
    sending.take();
    let content = answer.Content()?;
    let mut headers = pairs(&base(&answer.Headers()?))?;
    headers.extend(pairs(&base(&content.Headers()?))?);
    let mut body = Array::new();
    let buffer = content.ReadAsBufferAsync()?.await?;
    if buffer.Length()? > 0 {
        CryptographicBuffer::CopyToByteArray(&buffer, &mut body)?;
    }
    Ok(Response { status: answer.StatusCode()?.0 as u16, body: body.to_vec(), headers })
}

type Pairs =
    windows_collections::IIterable<windows_collections::IKeyValuePair<windows_core::HSTRING, windows_core::HSTRING>>;

fn pairs(all: &Pairs) -> windows_core::Result<Vec<(String, String)>> {
    let mut pairs = Vec::new();
    for pair in all {
        // As libsoup and the browsers have them.
        pairs.push((pair.Key()?.to_string_lossy().to_lowercase(), pair.Value()?.to_string_lossy()));
    }
    Ok(pairs)
}

/// Notes the address of a picture. Windows keeps those of all apps together, so the app has to know
/// which are its own.
fn remember(url: &str) {
    use std::io::Write;
    thread_local! {
        static SEEN: RefCell<std::collections::HashSet<String>> = RefCell::default();
    }
    if SEEN.with_borrow_mut(|seen| seen.insert(url.to_string())) {
        let folder = storage::folder(crate::Folder::Cache);
        let _ = std::fs::create_dir_all(&folder);
        let file = std::fs::OpenOptions::new().append(true).create(true).open(folder.join(KNOWN));
        // Without it only `forget_pictures` misses one.
        let _ = file.and_then(|mut file| writeln!(file, "{url}"));
    }
}

/// Forgets the pictures that were kept.
pub(super) fn forget_pictures() {
    let file = storage::folder(crate::Folder::Cache).join(KNOWN);
    for url in std::fs::read_to_string(&file).unwrap_or_default().lines() {
        let url: Vec<u16> = url.encode_utf16().chain([0]).collect();
        // SAFETY: the text ends with a zero and outlives the call. One that is not there is no harm.
        let _ = unsafe { super::bindings::DeleteUrlCacheEntryW(PCWSTR(url.as_ptr())) };
    }
    let _ = std::fs::remove_file(file);
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_address_of_a_file_leads_back_to_it() {
        let path = std::path::Path::new(r"C:\Users\Zoë\a b\100%.png");
        let address = super::address_of(path);
        assert_eq!(address, "file:///C:/Users/Zo%C3%AB/a%20b/100%25.png");
        assert_eq!(super::file_at(&address), std::path::Path::new("C:/Users/Zoë/a b/100%.png"));
    }
}
