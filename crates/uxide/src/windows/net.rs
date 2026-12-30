//! Requests, with the HTTP client of Windows. It knows the proxies and the certificates of the
//! system, and keeps pictures on the disk as long as their server allows.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::task::Poll;

use windows_core::{Array, Interface, PCWSTR};
use windows_future::IAsyncInfo;

use super::bindings::{
    CryptographicBuffer, HttpBaseProtocolFilter, HttpBufferContent, HttpCacheReadBehavior, HttpCacheWriteBehavior,
    HttpClient, HttpMethod, HttpProgress, HttpRequestMessage, HttpResponseMessage, IBuffer, IHttpContent, IHttpFilter,
    Uri,
};
use super::{base, storage};
use crate::files::path_of;
use crate::platform::{HttpDone, Request, Response, guard};
use crate::tasks::background;

mod second;

type Sending = windows_future::IAsyncOperationWithProgress<HttpResponseMessage, HttpProgress>;

thread_local! {
    static CLIENT: OnceCell<HttpClient> = const { OnceCell::new() };
    static KEEPING: OnceCell<HttpClient> = const { OnceCell::new() };
    /// The servers that only the client in `second.rs` reaches.
    static OTHERS: RefCell<HashSet<String>> = RefCell::default();
}

/// "A security error", also when the certificate is fine.
const NOT_SECURE: windows_core::HRESULT = windows_core::HRESULT(0x8007_2F8F_u32 as i32);

/// Where the addresses of pictures are kept, one in each line, to forget them later.
const KNOWN: &str = "pictures.txt";

pub(crate) fn client(keeps: bool) -> windows_core::Result<HttpClient> {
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
pub(crate) fn address_of(path: &std::path::Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    // `//server/folder` is a place on another computer.
    let mut address = if path.starts_with("//") { "file:" } else { "file:///" }.to_string();
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/:-_.~".contains(&byte) {
            address.push(byte.into());
        } else {
            address.push_str(&format!("%{byte:02X}"));
        }
    }
    address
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
        let answer = if request.url.starts_with("file://") {
            // Files that ship with the app, and those that the user has picked.
            let path = path_of(&request.url);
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

pub(crate) fn words_of(error: &windows_core::Error) -> String {
    let words = error.message();
    // Some errors of the network have only a number.
    if error.code() == NOT_SECURE {
        return "there is no secure connection to this server".to_string();
    }
    if words.trim().is_empty() { format!("the request failed ({:?})", error.code()) } else { words.trim().to_string() }
}

async fn ask(request: Request, keeps: bool, sending: &RefCell<Option<Sending>>) -> windows_core::Result<Response> {
    let server = crate::platform::origin(&request.url);
    if !OTHERS.with_borrow(|others| others.contains(&server)) {
        // Whether the request has arrived nobody knows then, so only one that may come twice is sent
        // again. The next one goes the other way from the beginning.
        let again = ["GET", "HEAD", "PUT", "DELETE", "OPTIONS"].contains(&&*request.method).then(|| request.clone());
        match (ask_first(request, keeps, sending).await, again) {
            (Err(error), again) if error.code() == NOT_SECURE => {
                OTHERS.with_borrow_mut(|others| others.insert(server));
                match again {
                    Some(again) => background(move || second::send(&again)).await,
                    None => Err(error),
                }
            }
            (answer, _) => answer,
        }
    } else {
        background(move || second::send(&request)).await
    }
}

async fn ask_first(
    request: Request,
    keeps: bool,
    sending: &RefCell<Option<Sending>>,
) -> windows_core::Result<Response> {
    let Request { method, url, headers, body } = request;
    if keeps {
        remember(&url);
    }
    let content = body.map(|body| content_of(&body)).transpose()?;
    let message = message(&method, &url, &headers, content)?;
    let operation = client(keeps)?.SendRequestAsync(&message)?;
    sending.replace(Some(operation.clone()));
    let answer = operation.await?;
    sending.take();
    let content = answer.Content()?;
    let mut headers = pairs(&base(&answer.Headers()?))?;
    headers.extend(pairs(&base(&content.Headers()?))?);
    let body = bytes_of(&content.ReadAsBufferAsync()?.await?)?;
    Ok(Response { status: answer.StatusCode()?.0 as u16, body, headers })
}

/// A request that is ready to be sent.
pub(crate) fn message(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    content: Option<IHttpContent>,
) -> windows_core::Result<HttpRequestMessage> {
    let message = HttpRequestMessage::Create(&HttpMethod::Create(method)?, &Uri::CreateUri(url)?)?;
    if let Some(content) = &content {
        message.SetContent(content)?;
    }
    for (name, value) in headers {
        // WinRT keeps those that describe the body in another place.
        if name.to_ascii_lowercase().starts_with("content-") {
            if let Some(content) = &content {
                content.Headers()?.TryAppendWithoutValidation(name, value)?;
            }
        } else {
            message.Headers()?.TryAppendWithoutValidation(name, value)?;
        }
    }
    Ok(message)
}

pub(crate) fn content_of(bytes: &[u8]) -> windows_core::Result<IHttpContent> {
    HttpBufferContent::CreateFromBuffer(&CryptographicBuffer::CreateFromByteArray(bytes)?)?.cast()
}

pub(crate) fn bytes_of(buffer: &IBuffer) -> windows_core::Result<Vec<u8>> {
    let mut bytes = Array::new();
    // It refuses to copy nothing.
    if buffer.Length()? > 0 {
        CryptographicBuffer::CopyToByteArray(buffer, &mut bytes)?;
    }
    Ok(bytes.to_vec())
}

/// Something that Windows does in the background, stopped when this is dropped. That does nothing
/// once it is done.
pub(crate) struct Stops(Option<IAsyncInfo>);

impl Stops {
    pub fn new(running: &impl Interface) -> Stops {
        Stops(running.cast().ok())
    }
}

impl Drop for Stops {
    fn drop(&mut self) {
        if let Some(running) = self.0.take() {
            let _ = running.Cancel();
        }
    }
}

/// Waits for something, but not for longer than this.
pub(crate) async fn within<T>(milliseconds: u32, work: impl IntoFuture<Output = T>) -> Option<T> {
    let (mut work, mut end) = (Box::pin(work.into_future()), Box::pin(crate::tasks::sleep(milliseconds)));
    std::future::poll_fn(|context| match work.as_mut().poll(context) {
        Poll::Ready(value) => Poll::Ready(Some(value)),
        Poll::Pending => end.as_mut().poll(context).map(|()| None),
    })
    .await
}

type Pairs =
    windows_collections::IIterable<windows_collections::IKeyValuePair<windows_core::HSTRING, windows_core::HSTRING>>;

pub(crate) fn pairs(all: &Pairs) -> windows_core::Result<Vec<(String, String)>> {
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
        static SEEN: RefCell<HashSet<String>> = RefCell::default();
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
    use crate::files::path_of;

    #[test]
    fn the_address_of_a_file_leads_back_to_it() {
        let path = std::path::Path::new(r"C:\Users\Zoë\a b\100%.png");
        let address = super::address_of(path);
        assert_eq!(address, "file:///C:/Users/Zo%C3%AB/a%20b/100%25.png");
        assert_eq!(path_of(&address), std::path::Path::new("C:/Users/Zoë/a b/100%.png"));
        let address = super::address_of(std::path::Path::new(r"\\server\files\a.png"));
        assert_eq!(address, "file://server/files/a.png");
        assert_eq!(path_of(&address), std::path::Path::new("//server/files/a.png"));
    }
}
