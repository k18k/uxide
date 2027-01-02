//! A web socket that sends back what it hears, by hand: it needs no more of RFC 6455 than this.

use std::future::poll_fn;
use std::io;
use std::pin::Pin;
use std::time::Duration;

use hyper::body::Incoming;
use hyper::header::{self, HeaderValue};
use hyper::rt::{Read, ReadBuf, Write};
use hyper::upgrade::Upgraded;
use hyper::{Request, Response, StatusCode};

use super::{Out, text};

const MOST: usize = 64 * 1024;
/// Somebody who says nothing for so long has gone.
const QUIET: Duration = Duration::from_secs(120);

pub fn accept(asked: Request<Incoming>) -> Response<Out> {
    let Some(key) = asked.headers().get(header::SEC_WEBSOCKET_KEY).and_then(|key| key.to_str().ok()) else {
        return text(StatusCode::BAD_REQUEST, "This is an address for a web socket");
    };
    let proof = base64(&sha1(format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes()));
    let mut response = text(StatusCode::SWITCHING_PROTOCOLS, "");
    let headers = response.headers_mut();
    headers.remove(header::CONTENT_TYPE);
    headers.insert(header::UPGRADE, HeaderValue::from_static("websocket"));
    headers.insert(header::CONNECTION, HeaderValue::from_static("Upgrade"));
    headers.insert(header::SEC_WEBSOCKET_ACCEPT, HeaderValue::from_str(&proof).expect("letters and digits"));
    tokio::spawn(async move {
        if let Ok(line) = hyper::upgrade::on(asked).await {
            let _ = echo(line).await;
        }
    });
    response
}

async fn echo(mut line: Upgraded) -> io::Result<()> {
    let (mut message, mut kind) = (Vec::new(), 0);
    loop {
        let mut head = [0; 2];
        tokio::time::timeout(QUIET, read(&mut line, &mut head)).await??;
        let (is_last, code) = (head[0] & 128 != 0, head[0] & 15);
        let size = match head[1] & 127 {
            126 => {
                let mut size = [0; 2];
                read(&mut line, &mut size).await?;
                u16::from_be_bytes(size).into()
            }
            127 => {
                let mut size = [0; 8];
                read(&mut line, &mut size).await?;
                usize::try_from(u64::from_be_bytes(size)).unwrap_or(usize::MAX)
            }
            size => size.into(),
        };
        // A browser and an app always hide what they send.
        if head[1] & 128 == 0 || size.saturating_add(message.len()) > MOST {
            return send(&mut line, 8, &1009_u16.to_be_bytes()).await;
        }
        let (mut mask, mut part) = ([0; 4], vec![0; size]);
        read(&mut line, &mut mask).await?;
        tokio::time::timeout(QUIET, read(&mut line, &mut part)).await??;
        part.iter_mut().zip(mask.iter().cycle()).for_each(|(byte, mask)| *byte ^= mask);
        match code {
            8 => return send(&mut line, 8, &part).await,
            9 => send(&mut line, 10, &part).await?,
            10 => {}
            _ => {
                kind = if code == 0 { kind } else { code };
                message.append(&mut part);
                if is_last {
                    send(&mut line, kind, &std::mem::take(&mut message)).await?;
                }
            }
        }
    }
}

async fn send(line: &mut Upgraded, kind: u8, message: &[u8]) -> io::Result<()> {
    let mut all = vec![128 | kind];
    match message.len() {
        size @ 0..126 => all.push(size as u8),
        size @ 126..65_536 => {
            all.push(126);
            all.extend((size as u16).to_be_bytes());
        }
        size => {
            all.push(127);
            all.extend((size as u64).to_be_bytes());
        }
    }
    all.extend(message);
    let mut rest = &all[..];
    while !rest.is_empty() {
        let size = poll_fn(|context| Pin::new(&mut *line).poll_write(context, rest)).await?;
        if size == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        rest = &rest[size..];
    }
    poll_fn(|context| Pin::new(&mut *line).poll_flush(context)).await
}

async fn read(line: &mut Upgraded, room: &mut [u8]) -> io::Result<()> {
    let mut start = 0;
    while start < room.len() {
        let mut buffer = ReadBuf::new(&mut room[start..]);
        poll_fn(|context| Pin::new(&mut *line).poll_read(context, buffer.unfilled())).await?;
        let size = buffer.filled().len();
        if size == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        start += size;
    }
    Ok(())
}

/// Only the handshake uses it, which is not about safety.
fn sha1(text: &[u8]) -> [u8; 20] {
    let mut state: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut all = text.to_vec();
    all.push(0x80);
    // The length follows at the end of the last block.
    all.resize((text.len() + 9).next_multiple_of(64), 0);
    let end = all.len() - 8;
    all[end..].copy_from_slice(&(text.len() as u64 * 8).to_be_bytes());
    for block in all.as_chunks::<64>().0 {
        let mut words = [0_u32; 80];
        for (word, bytes) in words.iter_mut().zip(block.as_chunks::<4>().0) {
            *word = u32::from_be_bytes(*bytes);
        }
        for at in 16..80 {
            words[at] = (words[at - 3] ^ words[at - 8] ^ words[at - 14] ^ words[at - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = state;
        for (at, word) in words.iter().enumerate() {
            let (mixed, number) = match at {
                0..20 => ((b & c) | (!b & d), 0x5A827999_u32),
                20..40 => (b ^ c ^ d, 0x6ED9EBA1),
                40..60 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let next = a.rotate_left(5).wrapping_add(mixed).wrapping_add(e).wrapping_add(number).wrapping_add(*word);
            (e, d, c, b, a) = (d, c, b.rotate_left(30), a, next);
        }
        for (own, new) in state.iter_mut().zip([a, b, c, d, e]) {
            *own = own.wrapping_add(new);
        }
    }
    let mut result = [0; 20];
    for (bytes, word) in result.as_chunks_mut::<4>().0.iter_mut().zip(state) {
        *bytes = word.to_be_bytes();
    }
    result
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let letters = bytes.chunks(3).flat_map(|part| {
        let all = part.iter().fold(0_u32, |all, byte| all << 8 | u32::from(*byte)) << (8 * (3 - part.len()));
        (0..4).map(move |at| if at > part.len() { '=' } else { LETTERS[(all >> (18 - 6 * at)) as usize & 63].into() })
    });
    letters.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_handshake_is_that_of_the_standard() {
        let proof = |key: &str| base64(&sha1(format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes()));
        assert_eq!(proof("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
        // Around the lengths where the end needs another block.
        let hex = |text: &str| sha1(text.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect::<String>();
        assert_eq!(hex(""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(hex("abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(hex(&"a".repeat(64)), "0098ba824b5c16427bd7a1122a5a442a25ec644d");
    }
}
