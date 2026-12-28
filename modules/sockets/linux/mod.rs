//! WebSockets of libsoup.

use std::cell::RefCell;
use std::collections::HashMap;

use uxide::linux::gtk4;

use glib::translate::{IntoGlib, ToGlibPtr};
use gtk4::{gio, glib};
use serde_json::{Value, json};
use soup::prelude::*;

use crate::bytes::Bytes;
use crate::module::{Cancel, Reply};

thread_local! {
    static OPEN: RefCell<HashMap<u32, soup::WebsocketConnection>> = RefCell::default();
}

fn socket(id: u32) -> Option<soup::WebsocketConnection> {
    OPEN.with_borrow(|open| open.get(&id).cloned()).filter(|socket| socket.state() == soup::WebsocketState::Open)
}

pub(super) fn connect(id: u32, url: String, reply: Reply<Value>) -> Cancel {
    let stop = gio::Cancellable::new();
    let lost = |why: &str| json!({ "closed": if why.is_empty() { "the connection was lost" } else { why } });
    let message = match crate::linux::net::message("GET", &url, &[]) {
        Ok((message, _)) => message,
        Err(error) => {
            glib::idle_add_local_once(move || reply(lost(&error)));
            return Box::new(|| {});
        }
    };
    let is_stopped = stop.clone();
    let opened = move |opened: Result<soup::WebsocketConnection, glib::Error>| {
        if is_stopped.is_cancelled() {
            return;
        }
        let socket = match opened {
            Ok(socket) => socket,
            Err(error) => return reply(lost(error.message())),
        };
        // libsoup closes the connection at 128 KB otherwise. Zero is without a limit, as elsewhere.
        socket.set_max_incoming_payload_size(0);
        // Finds out about a connection that is gone without a word.
        socket.set_keepalive_interval(30);
        let tell = reply.clone();
        socket.connect_message(move |_, kind, data| {
            let text = kind == soup::WebsocketDataType::Text.into_glib();
            tell(match text {
                true => json!({ "text": String::from_utf8_lossy(data) }),
                false => json!({ "bytes": crate::bytes::base64(data) }),
            });
        });
        let tell = reply.clone();
        socket.connect_closed(move |socket| {
            let is_known = OPEN
                .with_borrow_mut(|open| open.get(&id).is_some_and(|own| own == socket) && open.remove(&id).is_some());
            // Not when the app itself has closed it.
            if is_known {
                tell(lost(&socket.close_data().unwrap_or_default()));
            }
        });
        OPEN.with_borrow_mut(|open| open.insert(id, socket));
        reply(json!({ "open": true }));
    };
    let priority = glib::Priority::DEFAULT;
    crate::linux::session().websocket_connect_async(&message, None, &[], priority, Some(&stop), opened);
    Box::new(move || {
        stop.cancel();
        let socket = OPEN.with_borrow_mut(|open| open.remove(&id));
        if let Some(socket) = socket.filter(|socket| socket.state() == soup::WebsocketState::Open) {
            /// "The purpose is fulfilled", see RFC 6455.
            const DONE: u16 = 1000;
            socket.close(DONE, None);
        }
    })
}

pub(super) fn send(id: u32, text: String, reply: Reply<()>) {
    if let Some(socket) = socket(id) {
        send_message(&socket, soup::WebsocketDataType::Text, text.into_bytes());
    }
    reply(());
}

pub(super) fn send_bytes(id: u32, bytes: Bytes, reply: Reply<()>) {
    if let Some(socket) = socket(id) {
        send_message(&socket, soup::WebsocketDataType::Binary, bytes.0);
    }
    reply(());
}

/// The bindings have only a function for texts, and that one stops at a zero.
fn send_message(socket: &soup::WebsocketConnection, kind: soup::WebsocketDataType, data: Vec<u8>) {
    let data = glib::Bytes::from_owned(data);
    // SAFETY: the socket is open and `data` lives until after the call, which takes its own
    // reference to it. A text comes from a `String`, so it is valid UTF-8 as libsoup demands.
    unsafe {
        soup::ffi::soup_websocket_connection_send_message(
            socket.to_glib_none().0,
            kind.into_glib(),
            data.to_glib_none().0,
        );
    }
}
