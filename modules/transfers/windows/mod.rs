//! Large files straight between the network and the disk, never whole in memory.

use std::path::PathBuf;
use std::rc::Rc;

use uxv::{Json, json};
use windows_core::Interface;
use windows_future::AsyncOperationProgressHandler;

use super::Teller;
use crate::files::path_of;
use crate::module::{Cancel, Reply};
use crate::tasks::background;
use crate::windows::bindings::{
    Buffer, FileAccessMode, HttpCompletionOption, HttpProgress, HttpResponseMessage, HttpStreamContent, IHttpContent,
    IInputStream, IStorageFile, InputStreamOptions, StorageFile,
};
use crate::windows::net::{Stops, address_of, bytes_of, client, message, pairs, words_of};
use crate::windows::{base, from_afar};

fn told(error: windows_core::Error) -> String {
    words_of(&error)
}

fn start(reply: Reply<Json<'static>>, work: impl Future<Output = Result<Json<'static>, String>> + 'static) -> Cancel {
    let task = crate::tasks::start(async move {
        reply(work.await.unwrap_or_else(|error| json!({ "error": error })));
    });
    Box::new(move || crate::tasks::stop(task))
}

/// Removes a file that is not complete, also when the app cancels.
struct Unfinished(Option<PathBuf>);

impl Drop for Unfinished {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            // On another thread, after the one that may still write a piece.
            crate::windows::aside(
                move || {
                    for _ in 0..50 {
                        if std::fs::remove_file(&path).is_ok() {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                },
                |()| {},
            );
        }
    }
}

pub(super) fn download(
    url: String,
    method: String,
    headers: Vec<(String, String)>,
    name: String,
    reply: Reply<Json<'static>>,
) -> Cancel {
    let teller = Teller::new(&reply);
    start(reply, async move {
        let message = message(&method, &url, &headers, None).map_err(told)?;
        let asked = client(false)
            .and_then(|client| client.SendRequestWithOptionAsync(&message, HttpCompletionOption::ResponseHeadersRead));
        let asked = asked.map_err(told)?;
        let _stops = Stops::new(&asked);
        let answer = asked.await.map_err(told)?;
        let status = answer.StatusCode().map_err(told)?.0;
        if !(200..300).contains(&status) {
            return Ok(json!({ "status": status, "body": "" }));
        }
        let (content, total, mime) = about(&answer).map_err(told)?;

        // A folder for each, so that two files with one name do not meet.
        let folder = crate::platform::platform().folder(crate::Folder::Cache).unwrap_or_else(std::env::temp_dir);
        let folder = folder.join("downloads").join(crate::windows::random_name());
        let path = folder.join(&name);
        let own = path.clone();
        let made = background(move || {
            std::fs::create_dir_all(&folder)
                .and_then(|()| std::fs::File::create(own))
                .map_err(|error| error.to_string())
        });
        let mut target = made.await?;
        let mut unfinished = Unfinished(Some(path.clone()));
        let pieces = content.ReadAsInputStreamAsync().map_err(told)?.await.map_err(told)?;
        let mut bytes = 0;
        loop {
            const PIECE: u32 = 256 * 1024;
            let place = Buffer::Create(PIECE).map_err(told)?;
            let piece = pieces.ReadAsync(&place, PIECE, InputStreamOptions::Partial).map_err(told)?;
            let _stops = Stops::new(&piece);
            let piece = piece.await.and_then(|piece| bytes_of(&piece)).map_err(told)?;
            if piece.is_empty() {
                break;
            }
            bytes += piece.len() as u64;
            let written = background(move || {
                use std::io::Write;
                target.write_all(&piece).map(|()| target).map_err(|error| error.to_string())
            });
            target = written.await?;
            teller.tell(bytes, total);
        }
        unfinished.0 = None;
        Ok(json!({ "file": { "url": address_of(&path), "name": name, "mime": mime, "size": bytes } }))
    })
}

fn about(answer: &HttpResponseMessage) -> windows_core::Result<(IHttpContent, Option<u64>, String)> {
    let content = answer.Content()?;
    let head = content.Headers()?;
    // Of a compressed answer only the size on the way is known, and more than that arrives.
    let is_packed = pairs(&base(&head))?.iter().any(|(name, _)| name == "content-encoding");
    let total = head.ContentLength().ok().filter(|size| *size > 0 && !is_packed);
    let mime = head.ContentType().and_then(|kind| kind.MediaType()).unwrap_or_default();
    Ok((content, total, mime))
}

pub(super) fn upload(
    url: String,
    method: String,
    headers: Vec<(String, String)>,
    file: String,
    reply: Reply<Json<'static>>,
) -> Cancel {
    let teller = Rc::new(Teller::new(&reply));
    start(reply, async move {
        let sent = async {
            // Windows wants its own strokes here.
            let path = path_of(&file).to_string_lossy().replace('/', "\\");
            let source = StorageFile::GetFileFromPathAsync(&path)?.await?;
            let source = source.cast::<IStorageFile>()?.OpenAsync(FileAccessMode::Read)?.await?;
            let total = source.Size()?;
            let content = HttpStreamContent::CreateFromInputStream(&source.cast::<IInputStream>()?)?;
            let content: IHttpContent = content.cast()?;
            content.Headers()?.SetContentLength(Some(total))?;
            let message = message(&method, &url, &headers, Some(content))?;
            let asked = client(false)?.SendRequestAsync(&message)?;
            let _stops = Stops::new(&asked);
            let tell = from_afar(move |bytes: u64| teller.tell(bytes.min(total), Some(total)));
            asked.SetProgress(&AsyncOperationProgressHandler::<HttpResponseMessage, HttpProgress>::new(
                move |_, progress| {
                    if let Some(progress) = progress.as_ref().filter(|progress| progress.bytes_sent > 0) {
                        tell(progress.bytes_sent);
                    }
                    Ok(())
                },
            ))?;
            let answer = asked.await?;
            let content = answer.Content()?;
            let mut headers = pairs(&base(&answer.Headers()?))?;
            headers.extend(pairs(&base(&content.Headers()?))?);
            let body = bytes_of(&content.ReadAsBufferAsync()?.await?)?;
            Ok((answer.StatusCode()?.0, headers, body))
        };
        let (status, headers, body) = sent.await.map_err(told)?;
        Ok(json!({ "status": status, "body": String::from_utf8_lossy(&body), "headers": headers }))
    })
}
