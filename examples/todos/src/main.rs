//! `cargo run -p todos` starts the server on port 8790.
//!
//! It speaks just enough HTTP to need no other crate. Use a web framework for a
//! real one; the guide "One set of types for app and server" shows it with axum.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};

use uxide::headless::wait_for;
use uxide::{Request, Service};

fn main() -> std::io::Result<()> {
    // Any page may ask, also one of another address.
    let service = todos::server::service().allow_origin("*");
    let listener = TcpListener::bind("127.0.0.1:8790")?;
    println!("http://127.0.0.1:8790");
    for connection in listener.incoming() {
        let service = service.clone();
        std::thread::spawn(move || {
            if let Err(error) = connection.and_then(|connection| answer(&service, connection)) {
                eprintln!("{error}");
            }
        });
    }
    Ok(())
}

fn answer(service: &Service, mut connection: TcpStream) -> std::io::Result<()> {
    let mut reader = BufReader::new(connection.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut words = line.split_whitespace();
    let (Some(method), Some(url)) = (words.next(), words.next()) else { return Ok(()) };
    let mut request = Request::new(method, url);
    let mut length = 0;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.trim().split_once(": ") {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.parse().unwrap_or(0);
            }
            request = request.header(name, value);
        }
    }
    let mut body = Vec::new();
    // One byte more than allowed is enough to be refused.
    let limit = service.body_limit(&request.method, &request.url) as u64 + 1;
    reader.take(length.min(limit)).read_to_end(&mut body)?;
    request.body = Some(body);

    let response = wait_for(service.answer(request));
    let headers: String = response.headers.iter().map(|(name, value)| format!("{name}: {value}\r\n")).collect();
    write!(
        connection,
        "HTTP/1.1 {} \r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
        response.status,
        response.body.len()
    )?;
    connection.write_all(&response.body)
}
