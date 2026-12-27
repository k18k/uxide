//! The playground: a page to change an example and see it run.
//!
//!     cargo run --release            serves on http://localhost:8080
//!     cargo run --release -- check   builds every example and ends
//!
//! It compiles code of strangers, see README.md for what keeps that safe.

mod build;
mod http;
mod sheet;

use std::collections::HashMap;
use std::net::{IpAddr, TcpListener};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use build::{Builder, Failure};
use http::{Answer, Request};

const PAGE: &str = include_str!("page.html");
const LOGO: &str = include_str!("../../assets/logo/uxide-logo-color-on-light.svg");
const LOGO_DARK: &str = include_str!("../../assets/logo/uxide-logo-color-on-dark.svg");
const ICON: &str = include_str!("../../assets/logo/uxide-favicon.svg");

/// Name and code, the first one is there when the page opens.
const EXAMPLES: &[(&str, &str)] = &[
    ("Counter", include_str!("../examples/counter.rs")),
    ("Shopping list", include_str!("../examples/list.rs")),
    ("Form", include_str!("../examples/form.rs")),
    ("Drawing", include_str!("../examples/drawing.rs")),
];

/// Builds one address may ask for in a minute.
const EACH_MINUTE: usize = 12;

fn setting<T: std::str::FromStr>(name: &str, usual: T) -> T {
    std::env::var(name).ok().and_then(|value| value.parse().ok()).unwrap_or(usual)
}

/// Remembers when each address asked for builds.
#[derive(Default)]
struct Visitors(Mutex<HashMap<IpAddr, Vec<Instant>>>);

impl Visitors {
    fn may_build(&self, who: IpAddr) -> bool {
        let mut all = self.0.lock().unwrap_or_else(|broken| broken.into_inner());
        let recent = |time: &Instant| time.elapsed() < Duration::from_secs(60);
        all.retain(|_, times| times.iter().any(recent));
        let times = all.entry(who).or_default();
        times.retain(recent);
        if times.len() >= EACH_MINUTE {
            return false;
        }
        times.push(Instant::now());
        true
    }
}

fn page() -> String {
    let options: String = EXAMPLES.iter().map(|(name, _)| format!("<option>{name}</option>")).collect();
    let codes: String = EXAMPLES
        .iter()
        .map(|(name, code)| {
            let code = code.replace('&', "&amp;").replace('<', "&lt;");
            format!("<script type=\"text/plain\" data-example=\"{name}\">{code}</script>\n")
        })
        .collect();
    PAGE.replace("{{options}}", &options).replace("{{examples}}", &codes).replace("{{sheet}}", &sheet::html())
}

fn answer(request: &Request, who: IpAddr, builder: &Builder, visitors: &Visitors, page: &str) -> Answer {
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => Answer::page(page),
        ("GET", "/logo.svg") => Answer::ok("image/svg+xml", LOGO),
        ("GET", "/logo-dark.svg") => Answer::ok("image/svg+xml", LOGO_DARK),
        ("GET", "/icon.svg") => Answer::ok("image/svg+xml", ICON),
        ("GET", "/health") => Answer::ok("text/plain", "ok"),
        ("GET", path) if path.starts_with("/run/") => match builder.file(&path["/run/".len()..]) {
            Some((kind, contents)) => Answer::of_a_stranger(kind, contents),
            None => Answer::text(404, "There is nothing here. The app may be gone: build it again."),
        },
        ("POST", "/build") => {
            let Ok(code) = std::str::from_utf8(&request.body) else {
                return Answer::text(400, "The code is not UTF-8.");
            };
            // An app that is there already costs nothing.
            if let Some(id) = builder.ready(code) {
                return Answer::text(200, &format!("/run/{id}/"));
            }
            if !visitors.may_build(who) {
                return Answer::text(429, "That was a lot of builds. Wait a minute.");
            }
            match builder.build(code) {
                Ok(id) => Answer::text(200, &format!("/run/{id}/")),
                Err(Failure::Code(message)) => Answer::text(422, &message),
                Err(Failure::Busy) => Answer::text(503, "Many people are building now. Try again in a moment."),
                Err(Failure::Broken(message)) => {
                    eprintln!("error: {message}");
                    Answer::text(500, "The playground has a problem. It is not your code.")
                }
            }
        }
        ("GET" | "POST", _) => Answer::text(404, "There is nothing here."),
        _ => Answer::text(405, "Only GET and POST."),
    }
}

fn main() {
    let builder = match Builder::new(setting("PLAYGROUND_BUILDERS", 2)) {
        Ok(builder) => Arc::new(builder),
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
    };
    if std::env::args().nth(1).as_deref() == Some("check") {
        let mut failed = false;
        let all = sheet::all_snippets();
        for (name, code) in EXAMPLES.iter().copied().chain([("Cheat sheet", all.as_str())]) {
            let started = Instant::now();
            match builder.build(code) {
                Ok(id) => println!("{name}: {id} ({:.1} s)", started.elapsed().as_secs_f32()),
                Err(failure) => {
                    failed = true;
                    println!("{name}: {failure:?}");
                }
            }
        }
        std::process::exit(failed.into());
    }

    let port = setting("PORT", 8080_u16);
    let host = setting("HOST", "127.0.0.1".to_string());
    let listener = match TcpListener::bind((host.as_str(), port)) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("error: could not listen on {host}:{port}: {error}");
            std::process::exit(1);
        }
    };
    println!("The playground is on http://{host}:{port}");
    // Behind a proxy every connection comes from the proxy. Only then may the
    // header be believed: anybody else can write what they like into it.
    let proxy = setting("BEHIND_PROXY", false);
    let page: Arc<str> = page().into();
    let visitors = Arc::new(Visitors::default());
    for connection in listener.incoming().flatten() {
        let (builder, visitors, page) = (builder.clone(), visitors.clone(), page.clone());
        std::thread::spawn(move || {
            let Ok(peer) = connection.peer_addr() else { return };
            http::serve(connection, |request| {
                let who = request.forwarded.filter(|_| proxy).unwrap_or(peer.ip());
                answer(request, who, &builder, &visitors, &page)
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_may_not_build_without_end() {
        let visitors = Visitors::default();
        let (one, other) = ([1, 1, 1, 1].into(), [2, 2, 2, 2].into());
        assert!((0..EACH_MINUTE).all(|_| visitors.may_build(one)));
        assert!(!visitors.may_build(one));
        assert!(visitors.may_build(other));
    }

    #[test]
    fn code_of_an_example_cannot_end_the_script_it_is_in() {
        let page = page();
        assert!(!page.contains("{{"));
        assert_eq!(page.matches("<script type=\"text/plain\"").count(), EXAMPLES.len());
    }
}
