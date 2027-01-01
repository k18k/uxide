//! Large files on their way, with progress.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use uxide_macros::native_module;
use uxv::Json;

use crate::files::{PickedFile, file_name};
use crate::module::{Cancel, Events};
use crate::platform::{Request, Response};

#[cfg(uxide_gtk)]
mod gtk;
#[cfg(uxide_windows)]
mod windows;

/// Both report `{"bytes": 10, "total": 100}` and, once at the end,
/// `{"file": …}`, `{"status": 200, "body": "…"}` or `{"error": "…"}`.
#[native_module(ios = "UxideTransfers", android = "dev.uxide.Transfers", web = "UxideTransfers", gtk = gtk, windows = windows, mac)]
trait Transfers {
    fn download(url: String, method: String, headers: Vec<(String, String)>, name: String) -> Events<Json<'static>>;
    fn upload(url: String, method: String, headers: Vec<(String, String)>, file: String) -> Events<Json<'static>>;
}

/// Tells about progress, but not more often than somebody can see.
#[cfg(any(uxide_gtk, uxide_windows))]
struct Teller {
    reply: crate::module::Reply<Json<'static>>,
    last: std::cell::Cell<Option<std::time::Instant>>,
}

#[cfg(any(uxide_gtk, uxide_windows))]
impl Teller {
    fn new(reply: &crate::module::Reply<Json<'static>>) -> Teller {
        Teller { reply: reply.clone(), last: std::cell::Cell::new(None) }
    }

    fn tell(&self, bytes: u64, total: Option<u64>) {
        const PAUSE: std::time::Duration = std::time::Duration::from_millis(100);
        if Some(bytes) == total || self.last.get().is_none_or(|last| last.elapsed() > PAUSE) {
            self.last.set(Some(std::time::Instant::now()));
            (self.reply)(uxv::json!({ "bytes": bytes, "total": total }));
        }
    }
}

/// How far a file is on its way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    pub bytes: u64,
    /// `None` when the server does not say how large the file is.
    pub total: Option<u64>,
}

impl Progress {
    /// From 0 to 1, if the size is known.
    pub fn fraction(&self) -> Option<f64> {
        self.total.filter(|total| *total > 0).map(|total| (self.bytes as f64 / total as f64).min(1.0))
    }
}

/// A download or an upload that runs. It goes on when this is dropped.
#[derive(Clone)]
pub struct Transfer(Rc<RefCell<Option<Cancel>>>);

impl Transfer {
    /// Stops it. Its `done` does not run then.
    pub fn cancel(&self) {
        let cancel = self.0.take();
        if let Some(cancel) = cancel {
            cancel();
        }
    }

    fn start(
        events: Events<Json<'static>, Transfers>,
        progress: impl Fn(Progress) + 'static,
        done: impl FnOnce(&Json<'_>) + 'static,
    ) -> Transfer {
        let transfer = Transfer(Rc::new(RefCell::new(None)));
        let (own, done) = (transfer.clone(), Cell::new(Some(done)));
        let cancel = events.listen(move |event| {
            if let Some(bytes) = event["bytes"].as_number::<f64>() {
                progress(Progress {
                    bytes: bytes as u64,
                    total: event["total"].as_number::<f64>().map(|total| total as u64),
                });
            } else if let Some(done) = done.take() {
                own.cancel();
                done(&event);
            }
        });
        transfer.0.replace(Some(cancel));
        transfer
    }
}

fn error_in(event: &Json<'_>) -> String {
    match event["status"].as_number::<u64>() {
        Some(status) => format!("The server answered {status}"),
        None => event["error"].as_text().unwrap_or("The connection was lost").to_string(),
    }
}

impl Request {
    /// Loads the answer into a file called `name` instead of the memory, so
    /// it may be large. `progress` runs a few times a second. The file lives
    /// as long as the app runs, like one that the user picked: show it, or
    /// hand it out with [`PickedFile::share`] or [`PickedFile::save`].
    ///
    /// ```
    /// use uxide::prelude::*;
    ///
    /// fn load_report(shown: Signal<String>) {
    ///     Request::get("https://example.com/report.pdf").download(
    ///         "report.pdf",
    ///         move |progress| shown.set(format!("{:.0} %", progress.fraction().unwrap_or(0.0) * 100.0)),
    ///         move |file| match file {
    ///             Ok(file) => file.share(),
    ///             Err(error) => shown.set(error),
    ///         },
    ///     );
    /// }
    /// ```
    pub fn download(
        self,
        name: &str,
        progress: impl Fn(Progress) + 'static,
        done: impl FnOnce(Result<PickedFile, String>) + 'static,
    ) -> Transfer {
        let request = self.with_defaults();
        let events = Transfers::download(request.url, request.method, request.headers, file_name(name));
        Transfer::start(events, progress, move |event| {
            done(match &event["file"] {
                Json::Null => Err(error_in(event)),
                file => Ok(PickedFile::from_answer(file)),
            });
        })
    }

    /// Sends a file as the body, straight from where it is, so it may be
    /// large. For a form with fields see [`Request::send_form`].
    pub fn upload(
        self,
        file: &PickedFile,
        progress: impl Fn(Progress) + 'static,
        done: impl FnOnce(Result<Response, String>) + 'static,
    ) -> Transfer {
        let mut request = self.with_defaults();
        if !request.headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("Content-Type")) && !file.mime.is_empty() {
            request = request.header("Content-Type", &file.mime);
        }
        let events = Transfers::upload(request.url, request.method, request.headers, file.url.clone());
        Transfer::start(events, progress, move |event| {
            done(match event["status"].as_number::<u64>() {
                Some(status) => Ok(Response {
                    headers: crate::data::told_value(event["headers"].clone()).unwrap_or_default(),
                    status: status as u16,
                    body: event["body"].as_text().unwrap_or_default().as_bytes().to_vec(),
                }),
                None => Err(error_in(event)),
            });
        })
    }
}
