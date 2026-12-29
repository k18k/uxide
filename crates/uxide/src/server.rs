//! Puts the [router](crate::rpc) of an app on the network. With the feature `server`, and only on
//! computers: nothing of it can get into an app.
//!
//! ```no_run
//! # mod api {
//! #     use uxide::rpc;
//! #     #[rpc::root]
//! #     #[derive(Clone)]
//! #     pub struct App;
//! #     impl App { pub fn connect() -> std::io::Result<App> { Ok(App) } }
//! #     #[rpc::query]
//! #     pub async fn posts(app: App) -> rpc::Result<Vec<String>> { Ok(vec!["First".into()]) }
//! #     rpc::router! { posts }
//! # }
//! # use api::App;
//! fn main() -> std::io::Result<()> {
//!     uxide::server::run_blocking(api::router(App::connect()?), "127.0.0.1:8080")
//! }
//! ```
//!
//! It speaks HTTP/1.1 without encryption, and is meant to stand behind something that
//! speaks HTTPS and HTTP/2, such as Caddy or nginx.

use std::convert::Infallible;
use std::future::{Future, poll_fn};
use std::io;
use std::net::SocketAddr;
use std::pin::{Pin, pin};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use hyper::body::{Body, Bytes, Frame, Incoming, SizeHint};
use hyper::header::{HeaderName, HeaderValue};
use hyper::rt::{Read, ReadBufCursor, Sleep, Timer, Write};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream, ToSocketAddrs};
use tokio::sync::watch;
use tokio::time::{sleep, timeout};

use crate::platform::{Request, Response};
use crate::rpc::{Chunks, Refusal, Reply, Service, report};

/// Times that nobody has to change: what an honest app needs is far below them.
struct Patience {
    /// Until the head of a request is there. Also how long a connection may be idle.
    head: Duration,
    /// Between two parts of a body, and for the whole of it.
    part: Duration,
    body: Duration,
    /// For the open requests when the server is told to end.
    end: Duration,
}

const PATIENCE: Patience = Patience {
    head: Duration::from_secs(30),
    part: Duration::from_secs(15),
    body: Duration::from_secs(5 * 60),
    end: Duration::from_secs(10),
};

/// Serves until the process is told to end, with Ctrl+C or by the system. Then it takes
/// no new requests, and gives the open ones ten seconds. Needs a runtime of tokio; see
/// [`run_blocking`] for a `main` without one.
///
/// Fails only at the start, for example when another program has the address.
pub async fn run(service: Service, address: impl ToSocketAddrs) -> io::Result<()> {
    let listener = match std::env::var("UXIDE_RUN") {
        Ok(way) => {
            end_with_the_command();
            bind_for(&way, address).await?
        }
        Err(_) => TcpListener::bind(address).await?,
    };
    println!("Listening on http://{}", listener.local_addr()?);
    serve(service, listener, told_to_end(), PATIENCE).await;
    Ok(())
}

/// `uxide run` has started this server, and holds its standard input: that ends with the command,
/// also when somebody kills it.
fn end_with_the_command() {
    std::thread::spawn(|| {
        let _ = io::copy(&mut io::stdin(), &mut io::sink());
        std::process::exit(0);
    });
}

/// With `uxide run web --phone` a phone in the network has to reach the server too, which listens for
/// this computer alone otherwise. And when another program has the port, the next free one will do if
/// the command can tell the app.
async fn bind_for(way: &str, address: impl ToSocketAddrs) -> io::Result<TcpListener> {
    let all: Vec<SocketAddr> = tokio::net::lookup_host(address).await?.collect();
    let can_move = std::env::var_os("UXIDE_RUN_ELSEWHERE").is_some();
    let place = |own: &SocketAddr, further: u16| {
        let port = own.port().saturating_add(further);
        let is_wide = way == "phone" && own.ip().is_loopback();
        if is_wide { SocketAddr::from(([0, 0, 0, 0], port)) } else { SocketAddr::new(own.ip(), port) }
    };
    for further in 0.. {
        let places: Vec<_> = all.iter().map(|own| place(own, further)).collect();
        match TcpListener::bind(&places[..]).await {
            Err(error) if can_move && further < 50 && error.kind() == io::ErrorKind::AddrInUse => {}
            result => return result,
        }
    }
    unreachable!("the last try returns")
}

/// Like [`run`], for a plain `main`: it starts the runtime of tokio itself.
pub fn run_blocking(service: Service, address: impl ToSocketAddrs) -> io::Result<()> {
    tokio::runtime::Builder::new_multi_thread().enable_all().build()?.block_on(run(service, address))
}

async fn told_to_end() {
    let key = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let system = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut told) => _ = told.recv().await,
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let system = std::future::pending::<()>();
    let _ = first(key, system).await;
}

/// Waits for the first of two, and drops the other one.
async fn first<A, B>(one: impl Future<Output = A>, two: impl Future<Output = B>) -> Result<A, B> {
    let (mut one, mut two) = (pin!(one), pin!(two));
    poll_fn(|context| match one.as_mut().poll(context) {
        Poll::Ready(value) => Poll::Ready(Ok(value)),
        Poll::Pending => two.as_mut().poll(context).map(Err),
    })
    .await
}

async fn serve(service: Service, listener: TcpListener, end: impl Future<Output = ()>, patience: Patience) {
    // Every connection holds a receiver, so the sender knows when all are gone.
    let (ending, is_ending) = watch::channel(false);
    let mut end = pin!(end);
    loop {
        let Ok(next) = first(listener.accept(), end.as_mut()).await else { break };
        match next {
            Ok((stream, _)) => {
                let connection = connection(
                    service.clone(),
                    stream,
                    is_ending.clone(),
                    patience.head,
                    (patience.part, patience.body),
                );
                tokio::spawn(connection);
            }
            // Too many are open. Others end meanwhile.
            Err(error) => {
                report(&format!("no connection could be accepted: {error}"));
                sleep(Duration::from_millis(100)).await;
            }
        }
    }
    drop((listener, is_ending));
    let _ = ending.send(true);
    let _ = timeout(patience.end, ending.closed()).await;
}

async fn connection(
    service: Service,
    stream: TcpStream,
    is_ending: watch::Receiver<bool>,
    head: Duration,
    body: (Duration, Duration),
) {
    // Small messages of a stream should not wait for others.
    let _ = stream.set_nodelay(true);
    let ending = is_ending.clone();
    let answer = service_fn(move |asked| {
        let (service, ending) = (service.clone(), ending.clone());
        async move { Ok::<_, Infallible>(answer(service, asked, ending, body).await) }
    });
    let mut settings = http1::Builder::new();
    settings.timer(Clock).header_read_timeout(head);
    let mut connection = pin!(settings.serve_connection(Line(stream), answer));
    let mut is_ending = is_ending;
    // An app that goes away is no news.
    if first(connection.as_mut(), is_ending.wait_for(|is_ending| *is_ending)).await.is_ok() {
        return;
    }
    connection.as_mut().graceful_shutdown();
    let _ = connection.await;
}

async fn answer(
    service: Service,
    asked: hyper::Request<Incoming>,
    ending: watch::Receiver<bool>,
    (part, whole): (Duration, Duration),
) -> hyper::Response<Answer> {
    let (head, body) = asked.into_parts();
    let mut request = Request::new(head.method.as_str(), head.uri.to_string());
    for (name, value) in &head.headers {
        // What is no text cannot be read by anybody here.
        if let Ok(value) = value.to_str() {
            request = request.header(name.as_str(), value);
        }
    }
    let limit = service.body_limit(&request.url);
    let body = timeout(whole, read(body, limit, part)).await.unwrap_or(Err(Unread::TooSlow));
    let refused = match body {
        Ok(body) => {
            request.body = Some(body);
            None
        }
        Err(Unread::TooLarge) => Some(Refusal::new(413, format!("This is too large: at most {limit} bytes"))),
        Err(Unread::TooSlow) => Some(Refusal::new(408, "The connection is too slow")),
    };
    let is_refused = refused.is_some();
    let Reply { response, stream } = match refused {
        // Through the service, so that a page of another address can read it too.
        Some(refusal) => service.refuse(&request, refusal),
        None => service.reply(request).await,
    };
    let Response { status, body, headers } = response;
    let body = match stream {
        Some(stream) => Answer::Stream(stream, Box::pin(ended(ending))),
        None => Answer::Whole(Some(Bytes::from(body))),
    };
    let mut answer = hyper::Response::new(body);
    *answer.status_mut() = hyper::StatusCode::from_u16(status).unwrap_or(hyper::StatusCode::INTERNAL_SERVER_ERROR);
    for (name, value) in headers {
        if let (Ok(name), Ok(value)) = (name.parse::<HeaderName>(), HeaderValue::from_str(&value)) {
            answer.headers_mut().append(name, value);
        }
    }
    if is_refused {
        // The rest of the body is still on its way.
        answer.headers_mut().insert(hyper::header::CONNECTION, HeaderValue::from_static("close"));
    }
    answer
}

async fn ended(mut ending: watch::Receiver<bool>) {
    let _ = ending.wait_for(|is_ending| *is_ending).await;
}

enum Unread {
    TooLarge,
    TooSlow,
}

async fn read(body: Incoming, limit: usize, part: Duration) -> Result<Vec<u8>, Unread> {
    if body.size_hint().lower() > limit as u64 {
        return Err(Unread::TooLarge);
    }
    let (mut body, mut all) = (pin!(body), Vec::new());
    loop {
        let next = poll_fn(|context| body.as_mut().poll_frame(context));
        match timeout(part, next).await {
            Ok(None) => return Ok(all),
            Ok(Some(Ok(frame))) => {
                let Ok(data) = frame.into_data() else { continue };
                if all.len() + data.len() > limit {
                    return Err(Unread::TooLarge);
                }
                all.extend_from_slice(&data);
            }
            // The app is gone, and nobody reads the answer.
            Ok(Some(Err(_))) | Err(_) => return Err(Unread::TooSlow),
        }
    }
}

/// A connection of tokio in the words of hyper. The crate `hyper-util` has the same
/// without the copy, for one more dependency.
struct Line(TcpStream);

impl Read for Line {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        mut into: ReadBufCursor<'_>,
    ) -> Poll<io::Result<()>> {
        let mut room = [0; 8 * 1024];
        let most = room.len().min(into.remaining());
        let mut part = ReadBuf::new(&mut room[..most]);
        let result = Pin::new(&mut self.0).poll_read(context, &mut part);
        if let Poll::Ready(Ok(())) = result {
            into.put_slice(part.filled());
        }
        result
    }
}

impl Write for Line {
    fn poll_write(mut self: Pin<&mut Self>, context: &mut Context<'_>, part: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.0).poll_write(context, part)
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(context)
    }

    fn is_write_vectored(&self) -> bool {
        self.0.is_write_vectored()
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        parts: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.0).poll_write_vectored(context, parts)
    }
}

/// The time of tokio, for hyper.
#[derive(Clone)]
struct Clock;

struct Waiting(Pin<Box<tokio::time::Sleep>>);

impl Future for Waiting {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
        self.0.as_mut().poll(context)
    }
}

impl Sleep for Waiting {}

impl Timer for Clock {
    fn sleep(&self, time: Duration) -> Pin<Box<dyn Sleep>> {
        Box::pin(Waiting(Box::pin(sleep(time))))
    }

    fn sleep_until(&self, end: Instant) -> Pin<Box<dyn Sleep>> {
        Box::pin(Waiting(Box::pin(tokio::time::sleep_until(end.into()))))
    }
}

/// The body of an answer.
enum Answer {
    Whole(Option<Bytes>),
    /// With what says that the server ends.
    Stream(Chunks, Pin<Box<dyn Future<Output = ()> + Send>>),
}

impl Body for Answer {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        match &mut *self {
            Answer::Whole(body) => {
                Poll::Ready(body.take().filter(|body| !body.is_empty()).map(|body| Ok(Frame::data(body))))
            }
            Answer::Stream(stream, end) => {
                if end.as_mut().poll(context).is_ready() {
                    return Poll::Ready(None);
                }
                stream.poll_next(context).map(|part| part.map(|part| Ok(Frame::data(Bytes::from(part)))))
            }
        }
    }

    fn is_end_stream(&self) -> bool {
        matches!(self, Answer::Whole(None))
    }

    fn size_hint(&self) -> SizeHint {
        match self {
            Answer::Whole(body) => SizeHint::with_exact(body.as_ref().map_or(0, |body| body.len() as u64)),
            Answer::Stream(..) => SizeHint::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{SocketAddr, TcpStream};
    use tokio::sync::oneshot;

    use super::*;
    use crate::rpc::Topic;

    use api::App;

    mod api {
        use std::time::Duration;

        use crate::rpc;

        #[rpc::root]
        #[derive(Clone)]
        pub struct App {
            pub topic: rpc::Topic<String>,
        }

        #[rpc::mutation]
        pub async fn add(app: App, text: String) -> rpc::Result<usize> {
            app.topic.send(text.clone());
            Ok(text.len())
        }

        #[rpc::query]
        pub async fn slow(_app: App) -> rpc::Result<u32> {
            tokio::time::sleep(Duration::from_millis(300)).await;
            Ok(1)
        }

        #[rpc::subscription]
        pub async fn news(app: App) -> rpc::Result<rpc::Feed<String>> {
            Ok(app.topic.feed())
        }

        rpc::router! { add, slow, news }
    }

    struct Running {
        address: SocketAddr,
        topic: Topic<String>,
        end: Option<oneshot::Sender<()>>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl Running {
        fn start() -> Running {
            let topic = Topic::new();
            let service = api::router(App { topic: topic.clone() }).max_body(1000).allow_origin("*");
            let runtime = tokio::runtime::Runtime::new().unwrap();
            let listener = runtime.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
            let address = listener.local_addr().unwrap();
            let (end, told) = oneshot::channel();
            let short = Duration::from_millis(400);
            let patience = Patience { head: short, part: short, body: short * 2, end: Duration::from_secs(5) };
            let thread = std::thread::spawn(move || {
                runtime.block_on(serve(service, listener, async { _ = told.await }, patience));
            });
            Running { address, topic, end: Some(end), thread: Some(thread) }
        }

        fn connect(&self) -> TcpStream {
            let stream = TcpStream::connect(self.address).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            stream
        }

        /// Sends a text as it is, and gives everything until the connection ends.
        fn ask(&self, text: &str) -> String {
            let mut stream = self.connect();
            stream.write_all(text.as_bytes()).unwrap();
            let mut answer = String::new();
            let _ = stream.read_to_string(&mut answer);
            answer
        }

        fn stop(&mut self) {
            if let Some(end) = self.end.take() {
                let _ = end.send(());
            }
            if let Some(thread) = self.thread.take() {
                thread.join().unwrap();
            }
        }
    }

    impl Drop for Running {
        fn drop(&mut self) {
            self.stop();
        }
    }

    fn post(body: &str) -> String {
        format!(
            "POST /rpc/add HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
    }

    #[test]
    fn a_call_over_the_network_reaches_its_procedure() {
        let server = Running::start();
        let answer = server.ask(&post(r#"{"text":"four"}"#));
        assert!(answer.starts_with("HTTP/1.1 200 OK") && answer.ends_with("\r\n\r\n4"), "{answer}");
        assert!(answer.to_lowercase().contains("content-type: application/json"), "{answer}");
        assert!(server.ask("POST /rpc/no HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").contains(" 404 "));
        // In parts, without a length.
        let parts = "POST /rpc/add HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nConnection: close\r\nTransfer-Encoding: chunked\r\n\r\n\
                     8\r\n{\"text\":\r\n5\r\n\"ab\"}\r\n0\r\n\r\n";
        assert!(server.ask(parts).ends_with("\r\n\r\n2"));
    }

    #[test]
    fn a_body_that_is_too_large_is_not_read_to_its_end() {
        let server = Running::start();
        // Only the head: the length says enough.
        let head = "POST /rpc/add HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nOrigin: https://a.b\r\nContent-Length: 5000000000\r\n\r\n";
        let start = Instant::now();
        let answer = server.ask(head).to_lowercase();
        assert!(answer.contains(" 413 ") && answer.contains("access-control-allow-origin: *"), "{answer}");
        assert!(start.elapsed() < Duration::from_millis(300));
        let chunk = format!("400\r\n{}\r\n", "x".repeat(0x400));
        let parts = format!(
            "POST /rpc/add HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n{chunk}{chunk}"
        );
        assert!(server.ask(&parts).contains(" 413 "));
    }

    #[test]
    fn a_connection_that_says_nothing_is_closed() {
        let server = Running::start();
        for begin in ["", "POST /rpc/add HT", "POST /rpc/slow HTTP/1.1\r\nHost: x\r\n"] {
            let start = Instant::now();
            server.ask(begin);
            let took = start.elapsed();
            assert!(took > Duration::from_millis(300) && took < Duration::from_secs(3), "{begin:?} took {took:?}");
        }
        let half =
            "POST /rpc/add HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: 20\r\n\r\n{\"te";
        assert!(server.ask(half).contains(" 408 "));
    }

    #[test]
    fn a_stream_goes_out_at_once_and_ends_with_the_server() {
        let mut server = Running::start();
        let mut stream = server.connect();
        stream.write_all(b"POST /rpc/news HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut lines = BufReader::new(stream).lines().map_while(Result::ok);
        assert!(lines.by_ref().any(|line| line == "event: start"));
        server.topic.send("Hello".to_string());
        assert!(lines.by_ref().any(|line| line == "data: \"Hello\""));
        let start = Instant::now();
        server.stop();
        assert!(start.elapsed() < Duration::from_secs(2), "the open stream does not hold it up");
        assert_eq!(lines.last().as_deref(), Some(""));
    }

    #[test]
    fn an_open_request_is_answered_before_the_server_ends() {
        let mut server = Running::start();
        let mut stream = server.connect();
        stream.write_all(b"POST /rpc/slow HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        std::thread::sleep(Duration::from_millis(100));
        server.stop();
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer);
        assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");
        assert!(TcpStream::connect(server.address).is_err());
    }
}
