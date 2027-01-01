//! WebSockets of Windows.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};

use uxv::{Json, json};
use windows_core::Interface;
use windows_time::TimeSpan;

use crate::bytes::Bytes;
use crate::module::{Cancel, Reply};
use crate::windows::bindings::{
    CryptographicBuffer, IMessageWebSocket3, IMessageWebSocketControl2, IWebSocket, MessageWebSocket,
    SocketMessageType, Uri,
};
use crate::windows::from_afar;
use crate::windows::net::{Stops, words_of};

struct Open {
    socket: MessageWebSocket,
    /// Windows takes one message after another, so the others wait.
    waiting: VecDeque<(SocketMessageType, Vec<u8>)>,
    is_sending: bool,
}

thread_local! {
    static OPEN: RefCell<HashMap<u32, Open>> = RefCell::default();
}

/// What a socket tells from a thread of Windows.
enum News {
    Message(Json<'static>),
    Closed(String),
}

fn lost(why: &str) -> Json<'static> {
    json!({ "closed": if why.is_empty() { "the connection was lost" } else { why } })
}

fn prepare(id: u32, reply: &Reply<Json<'static>>) -> windows_core::Result<MessageWebSocket> {
    let socket = MessageWebSocket::new()?;
    let settings = socket.Control()?;
    // Windows gives up at 64 KB otherwise. This is without a limit, as elsewhere.
    settings.SetMaxMessageSize(u32::MAX)?;
    // Finds out about a connection that is gone without a word.
    settings.cast::<IMessageWebSocketControl2>()?.SetDesiredUnsolicitedPongInterval(TimeSpan::from_seconds(30))?;
    let tell = reply.clone();
    let hear = std::sync::Arc::new(from_afar(move |news| match news {
        News::Message(message) => tell(message),
        News::Closed(why) => {
            // Not when the app itself has closed it.
            if OPEN.with_borrow_mut(|open| open.remove(&id)).is_some() {
                tell(lost(&why));
            }
        }
    }));
    let said = hear.clone();
    socket
        .MessageReceived(move |_, message| {
            let Some(message) = message.as_ref() else { return };
            let read = || {
                let reader = message.GetDataReader()?;
                let mut bytes = vec![0; reader.UnconsumedBufferLength()? as usize];
                reader.ReadBytes(&mut bytes)?;
                Ok::<_, windows_core::Error>(match message.MessageType()? {
                    SocketMessageType::Utf8 => json!({ "text": String::from_utf8_lossy(&bytes) }),
                    _ => json!({ "bytes": crate::bytes::base64(&bytes) }),
                })
            };
            // Instead of a message comes the reason why there are no more.
            said(read().map_or_else(|error| News::Closed(words_of(&error)), News::Message));
        })?
        .into_token();
    socket
        .cast::<IWebSocket>()?
        .Closed(move |_, end| {
            hear(News::Closed(end.as_ref().and_then(|end| end.Reason().ok()).unwrap_or_default()));
        })?
        .into_token();
    Ok(socket)
}

pub(super) fn connect(id: u32, url: String, reply: Reply<Json<'static>>) -> Cancel {
    let task = crate::tasks::start(async move {
        let opened = async {
            let socket = prepare(id, &reply)?;
            let connected = socket.cast::<IWebSocket>()?.ConnectAsync(&Uri::CreateUri(&url)?)?;
            let _stops = Stops::new(&connected);
            connected.await?;
            Ok::<_, windows_core::Error>(socket)
        };
        match opened.await {
            Ok(socket) => {
                OPEN.with_borrow_mut(|open| {
                    open.insert(id, Open { socket, waiting: VecDeque::new(), is_sending: false })
                });
                reply(json!({ "open": true }));
            }
            Err(error) => reply(lost(&words_of(&error))),
        }
    });
    Box::new(move || {
        crate::tasks::stop(task);
        if let Some(open) = OPEN.with_borrow_mut(|open| open.remove(&id)) {
            /// "The purpose is fulfilled", see RFC 6455.
            const DONE: u16 = 1000;
            let _ = open.socket.cast::<IWebSocket>().and_then(|socket| socket.CloseWithStatus(DONE, ""));
        }
    })
}

pub(super) fn send(id: u32, text: String, reply: Reply<()>) {
    add(id, SocketMessageType::Utf8, text.into_bytes());
    reply(());
}

pub(super) fn send_bytes(id: u32, bytes: Bytes, reply: Reply<()>) {
    add(id, SocketMessageType::Binary, bytes.0);
    reply(());
}

fn add(id: u32, kind: SocketMessageType, bytes: Vec<u8>) {
    let is_first = OPEN.with_borrow_mut(|open| {
        let Some(open) = open.get_mut(&id) else { return false };
        open.waiting.push_back((kind, bytes));
        !std::mem::replace(&mut open.is_sending, true)
    });
    if is_first {
        crate::tasks::start(async move {
            while let Some((socket, kind, bytes)) = next(id) {
                // The socket tells itself when the connection is gone.
                let _ = send_one(&socket, kind, &bytes).await;
            }
        });
    }
}

fn next(id: u32) -> Option<(MessageWebSocket, SocketMessageType, Vec<u8>)> {
    OPEN.with_borrow_mut(|open| {
        let open = open.get_mut(&id)?;
        let next = open.waiting.pop_front();
        open.is_sending = next.is_some();
        next.map(|(kind, bytes)| (open.socket.clone(), kind, bytes))
    })
}

async fn send_one(socket: &MessageWebSocket, kind: SocketMessageType, bytes: &[u8]) -> windows_core::Result<()> {
    socket.Control()?.SetMessageType(kind)?;
    let bytes = CryptographicBuffer::CreateFromByteArray(bytes)?;
    socket.cast::<IMessageWebSocket3>()?.SendFinalFrameAsync(&bytes)?.await?;
    Ok(())
}
