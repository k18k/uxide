//! A response that goes on, piece by piece.

use std::time::Duration;

use uxide::gtk::gtk4;

use gtk4::{gio, glib};
use serde_json::{Value, json};
use soup::prelude::*;

use crate::module::{Cancel, Reply};

/// The server says something at least every 15 seconds.
const SILENCE: Duration = Duration::from_secs(45);

pub(super) fn open(url: String, headers: Vec<(String, String)>, body: String, reply: Reply<Value>) -> Cancel {
    let task = glib::spawn_future_local(async move {
        let end = listen(&url, &headers, body, &reply).await;
        reply(end.unwrap_or_else(|error| json!({ "closed": error })));
    });
    // What waits in it is stopped too, as it is dropped.
    Box::new(move || task.abort())
}

async fn listen(url: &str, headers: &[(String, String)], body: String, reply: &Reply<Value>) -> Result<Value, String> {
    const PIECE: usize = 16 * 1024;
    let told = |error: glib::Error| error.message().to_string();
    let silent = |_| "the server has said nothing for too long".to_string();
    let (message, content_type) = crate::gtk::net::message("POST", url, headers)?;
    let body = glib::Bytes::from_owned(body.into_bytes());
    message.set_request_body_from_bytes(content_type.as_deref(), Some(&body));
    let answer = crate::gtk::session().send_future(&message, glib::Priority::DEFAULT);
    let answer: gio::InputStream = glib::future_with_timeout(SILENCE, answer).await.map_err(silent)?.map_err(told)?;
    let status = message.status_code();
    let is_open = status == 200;
    if is_open {
        reply(json!({ "open": true }));
    }
    let mut waiting = Vec::new();
    loop {
        let piece = answer.read_bytes_future(PIECE, glib::Priority::DEFAULT);
        let piece = glib::future_with_timeout(SILENCE, piece).await.map_err(silent)?.map_err(told)?;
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

/// Takes what is complete: a piece can end in the middle of a letter.
fn take_text(waiting: &mut Vec<u8>) -> String {
    let complete = match std::str::from_utf8(waiting) {
        Err(error) if error.error_len().is_none() => error.valid_up_to(),
        _ => waiting.len(),
    };
    String::from_utf8_lossy(&waiting.drain(..complete).collect::<Vec<_>>()).into_owned()
}

#[cfg(test)]
mod tests {
    use super::take_text;

    #[test]
    fn a_letter_that_is_cut_in_two_waits_for_its_end() {
        let whole = "zażółć".as_bytes();
        let mut waiting = whole[..3].to_vec();
        assert_eq!(take_text(&mut waiting), "za");
        waiting.extend_from_slice(&whole[3..]);
        assert_eq!(take_text(&mut waiting), "żółć");
        assert!(waiting.is_empty());
    }
}
