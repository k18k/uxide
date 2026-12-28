//! Requests, with libsoup, the HTTP client of GNOME.

use std::cell::OnceCell;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use soup::prelude::*;

use crate::platform::{HttpDone, Request, Response, guard, platform};

thread_local! {
    static SESSION: OnceCell<soup::Session> = const { OnceCell::new() };
    /// For pictures: it keeps them on the disk as long as their server allows.
    static KEEPING: OnceCell<(soup::Session, Option<soup::Cache>)> = const { OnceCell::new() };
}

pub(crate) fn session() -> soup::Session {
    SESSION.with(|cell| cell.get_or_init(soup::Session::new).clone())
}

fn keeping() -> (soup::Session, Option<soup::Cache>) {
    KEEPING.with(|cell| {
        cell.get_or_init(|| {
            let session = soup::Session::new();
            let folder = platform().folder(crate::Folder::Cache).map(|folder| folder.join("pictures"));
            let cache = folder.map(|folder| {
                let cache = soup::Cache::new(folder.to_str(), soup::CacheType::SingleUser);
                /// In bytes.
                const MOST: u32 = 200 * 1024 * 1024;
                cache.set_max_size(MOST);
                cache.load();
                session.add_feature(&cache);
                cache
            });
            (session, cache)
        })
        .clone()
    })
}

/// Forgets the pictures that were kept.
pub(super) fn forget_pictures() {
    if let (_, Some(cache)) = keeping() {
        cache.clear();
    }
}

/// Writes down which pictures are kept, for the next start.
pub(super) fn end() {
    let _ = KEEPING.try_with(|cell| {
        if let Some((_, Some(cache))) = cell.get() {
            cache.flush();
            cache.dump();
        }
    });
}

pub(super) fn send(request: Request, done: HttpDone) {
    start(&session(), request, done);
}

/// Like [`send`]. The returned function closes the connection.
pub(super) fn send_to_stop(request: Request, done: HttpDone) -> impl Fn() + 'static {
    let stop = start(&session(), request, done);
    move || stop.cancel()
}

/// Like [`send`], for a picture. The returned function stops it.
pub(super) fn send_kept(request: Request, done: HttpDone) -> impl Fn() + 'static {
    let stop = start(&keeping().0, request, done);
    move || stop.cancel()
}

fn start(session: &soup::Session, request: Request, done: HttpDone) -> gio::Cancellable {
    let stop = gio::Cancellable::new();
    let Request { method, url, headers, body } = request;
    // Files that ship with the app, and those that the user has picked.
    if url.starts_with("file:") {
        let file = gio::File::for_uri(&url);
        file.load_contents_async(Some(&stop), move |answer| {
            guard(|| match answer {
                Ok((contents, _)) => done(Ok(Response::new(200).with_body(contents.to_vec()))),
                Err(error) if error.matches(gio::IOErrorEnum::NotFound) => done(Ok(Response::new(404))),
                Err(error) => done(Err(error.message().to_string())),
            });
        });
        return stop;
    }
    let (message, content_type) = match message(&method, &url, &headers) {
        Ok(made) => made,
        Err(error) => {
            super::soon(move || done(Err(error)));
            return stop;
        }
    };
    if let Some(body) = body {
        message.set_request_body_from_bytes(content_type.as_deref(), Some(&glib::Bytes::from_owned(body)));
    }
    let own = message.clone();
    session.send_and_read_async(&message, glib::Priority::DEFAULT, Some(&stop), move |answer| {
        let answer = match answer {
            Ok(body) => {
                Ok(Response { status: own.status_code() as u16, body: body.to_vec(), headers: headers_of(&own) })
            }
            Err(error) => Err(error.message().to_string()),
        };
        guard(|| done(answer));
    });
    stop
}

/// A request that has not left, and the `Content-Type` for its body.
pub(crate) fn message(
    method: &str,
    url: &str,
    headers: &[(String, String)],
) -> Result<(soup::Message, Option<String>), String> {
    let message = soup::Message::new(method, url).map_err(|_| format!("{url} is not an address"))?;
    let mut content_type = None;
    if let Some(all) = message.request_headers() {
        for (name, value) in headers {
            // libsoup sets it together with the body.
            if name.eq_ignore_ascii_case("content-type") {
                content_type = Some(value.clone());
            } else {
                all.append(name, value);
            }
        }
    }
    Ok((message, content_type))
}

pub(crate) fn headers_of(message: &soup::Message) -> Vec<(String, String)> {
    let mut headers = Vec::new();
    if let Some(all) = message.response_headers() {
        all.foreach(|name, value| headers.push((name.to_string(), value.to_string())));
    }
    headers
}
