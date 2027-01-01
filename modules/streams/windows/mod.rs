//! A response that goes on, piece by piece.

use uxv::{Json, json};

use super::take_text;
use crate::module::{Cancel, Reply};
use crate::windows::bindings::{Buffer, HttpCompletionOption, InputStreamOptions};
use crate::windows::net::{Stops, bytes_of, client, content_of, message, within, words_of};

/// The server says something at least every 15 seconds.
const SILENCE: u32 = 45_000;

pub(super) fn open(url: String, headers: Vec<(String, String)>, body: String, reply: Reply<Json<'static>>) -> Cancel {
    let task = crate::tasks::start(async move {
        let end = listen(&url, &headers, body, &reply).await;
        reply(end.unwrap_or_else(|error| json!({ "closed": error })));
    });
    // What waits in it is stopped too, as it is dropped.
    Box::new(move || crate::tasks::stop(task))
}

async fn listen(
    url: &str,
    headers: &[(String, String)],
    body: String,
    reply: &Reply<Json<'static>>,
) -> Result<Json<'static>, String> {
    const PIECE: u32 = 16 * 1024;
    let told = |error: windows_core::Error| words_of(&error);
    let silent = || "the server has said nothing for too long".to_string();
    let content = content_of(body.as_bytes()).map_err(told)?;
    let message = message("POST", url, headers, Some(content)).map_err(told)?;
    let asked = client(false)
        .and_then(|client| client.SendRequestWithOptionAsync(&message, HttpCompletionOption::ResponseHeadersRead));
    let asked = asked.map_err(told)?;
    let _stops = Stops::new(&asked);
    let answer = within(SILENCE, asked).await.ok_or_else(silent)?.map_err(told)?;
    let status = answer.StatusCode().map_err(told)?.0;
    let is_open = status == 200;
    if is_open {
        reply(json!({ "open": true }));
    }
    let pieces = answer.Content().and_then(|content| content.ReadAsInputStreamAsync()).map_err(told)?;
    let pieces = pieces.await.map_err(told)?;
    let mut waiting = Vec::new();
    loop {
        let place = Buffer::Create(PIECE).map_err(told)?;
        let piece = pieces.ReadAsync(&place, PIECE, InputStreamOptions::Partial).map_err(told)?;
        let _stops = Stops::new(&piece);
        let piece = within(SILENCE, piece).await.ok_or_else(silent)?.and_then(|piece| bytes_of(&piece));
        let piece = piece.map_err(told)?;
        if piece.is_empty() {
            break;
        }
        waiting.extend_from_slice(&piece);
        if is_open {
            let text = take_text(&mut waiting);
            if !text.is_empty() {
                reply(json!({ "text": text }));
            }
        }
    }
    if is_open {
        return Ok(json!({ "closed": "ended by the server" }));
    }
    Ok(json!({ "refused": status, "body": String::from_utf8_lossy(&waiting) }))
}
