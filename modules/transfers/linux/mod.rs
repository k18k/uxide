//! Large files straight between the network and the disk, never whole in memory.

use std::cell::Cell;
use std::time::{Duration, Instant};

use uxide::linux::gtk4;

use gtk4::{gio, glib};
use serde_json::{Value, json};
use soup::prelude::*;

use crate::linux::{headers_of, session};
use crate::module::{Cancel, Reply};

const PIECE: usize = 64 * 1024;
const PRIORITY: glib::Priority = glib::Priority::DEFAULT;

fn told(error: glib::Error) -> String {
    error.message().to_string()
}

/// Tells about progress, but not more often than somebody can see.
struct Teller {
    reply: Reply<Value>,
    last: Cell<Option<Instant>>,
}

impl Teller {
    fn tell(&self, bytes: u64, total: Option<u64>) {
        const PAUSE: Duration = Duration::from_millis(100);
        if Some(bytes) == total || self.last.get().is_none_or(|last| last.elapsed() > PAUSE) {
            self.last.set(Some(Instant::now()));
            (self.reply)(json!({ "bytes": bytes, "total": total }));
        }
    }
}

fn start(reply: Reply<Value>, work: impl Future<Output = Result<Value, String>> + 'static) -> Cancel {
    let task = glib::spawn_future_local(async move {
        reply(work.await.unwrap_or_else(|error| json!({ "error": error })));
    });
    Box::new(move || task.abort())
}

/// Removes a file that is not complete, also when the app cancels.
struct Unfinished(Option<gio::File>);

impl Drop for Unfinished {
    fn drop(&mut self) {
        if let Some(file) = self.0.take() {
            let _ = file.delete(gio::Cancellable::NONE);
        }
    }
}

pub(super) fn download(
    url: String,
    method: String,
    headers: Vec<(String, String)>,
    name: String,
    reply: Reply<Value>,
) -> Cancel {
    let teller = Teller { reply: reply.clone(), last: Cell::new(None) };
    start(reply, async move {
        let (message, _) = crate::linux::net::message(&method, &url, &headers)?;
        let answer = session().send_future(&message, PRIORITY).await.map_err(told)?;
        let status = message.status_code();
        if !(200..300).contains(&status) {
            return Ok(json!({ "status": status, "body": "" }));
        }
        let head = message.response_headers();
        // Of a compressed answer only the size on the way is known, and more than that arrives.
        let is_packed = head.as_ref().is_some_and(|head| head.one("Content-Encoding").is_some());
        let total = head.as_ref().map(|head| head.content_length()).filter(|size| *size > 0 && !is_packed);
        let mime = head.and_then(|head| head.content_type()).map(|(mime, _)| mime.to_string()).unwrap_or_default();

        // A folder for each, so that two files with one name do not meet.
        let folder = crate::platform::platform().folder(crate::Folder::Cache).unwrap_or_else(std::env::temp_dir);
        let folder = folder.join("downloads").join(glib::uuid_string_random());
        std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        let file = gio::File::for_path(folder.join(&name));
        let mut unfinished = Unfinished(Some(file.clone()));
        let target = file.replace_future(None, false, gio::FileCreateFlags::PRIVATE, PRIORITY).await.map_err(told)?;
        let mut bytes = 0;
        loop {
            let piece = answer.read_bytes_future(PIECE, PRIORITY).await.map_err(told)?;
            if piece.is_empty() {
                break;
            }
            bytes += piece.len() as u64;
            let (_, _, failed) = target.write_all_future(piece, PRIORITY).await.map_err(|(_, error)| told(error))?;
            if let Some(error) = failed {
                return Err(told(error));
            }
            teller.tell(bytes, total.map(|total| total as u64));
        }
        target.close_future(PRIORITY).await.map_err(told)?;
        unfinished.0 = None;
        Ok(json!({ "file": { "url": file.uri().as_str(), "name": name, "mime": mime, "size": bytes } }))
    })
}

pub(super) fn upload(
    url: String,
    method: String,
    headers: Vec<(String, String)>,
    file: String,
    reply: Reply<Value>,
) -> Cancel {
    let teller = Teller { reply: reply.clone(), last: Cell::new(None) };
    start(reply, async move {
        let (message, content_type) = crate::linux::net::message(&method, &url, &headers)?;
        let file = gio::File::for_uri(&file);
        let flags = gio::FileQueryInfoFlags::NONE;
        let about = file.query_info_future("standard::size", flags, PRIORITY).await.map_err(told)?;
        let total = about.size();
        let source = file.read_future(PRIORITY).await.map_err(told)?;
        message.set_request_body(content_type.as_deref(), Some(&source), total as isize);
        let sent = Cell::new(0);
        message.connect_wrote_body_data(move |_, piece| {
            sent.set(sent.get() + u64::from(piece));
            crate::platform::guard(|| teller.tell(sent.get(), Some(total as u64)));
        });
        let body = session().send_and_read_future(&message, PRIORITY).await.map_err(told)?;
        let body = String::from_utf8_lossy(&body);
        Ok(json!({ "status": message.status_code(), "body": body, "headers": headers_of(&message) }))
    })
}
