//! The playground: a page to change an example and see it run.
//!
//!     cargo run --release            serves on http://localhost:8080
//!     cargo run --release -- check   builds every example and ends
//!
//! It compiles code of strangers, see README.md for what keeps that safe.

mod analyzer;
mod build;
mod http;
mod monaco;
mod sheet;

use std::collections::HashMap;
use std::net::{IpAddr, TcpListener};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use analyzer::Analyzer;
use build::{Builder, Failure};
use http::{Answer, Request};
use monaco::Monaco;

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

/// What `check` must see refused: each could give orders to wasm-bindgen, which
/// runs on the server after the compiler. Added to the first example.
const REFUSED: &[(&str, &str)] = &[
    ("A section of its own", "#[unsafe(link_section = \"notes\")]\nstatic NOTE: [u8; 4] = *b\"note\";\n"),
    ("An export of its own", "#[unsafe(no_mangle)]\npub extern \"C\" fn note() {}\n"),
    (
        "A section inside a function",
        "fn note() {\n    #[unsafe(link_section = \"notes\")]\n    static NOTE: u8 = 0;\n}\n",
    ),
    (
        "A section inside a macro",
        "fn note() -> impl IntoView {\n    ux! { Text { {\n        #[unsafe(link_section = \"notes\")]\n        static NOTE: u8 = 0;\n        \"note\"\n    } } }\n}\n",
    ),
    ("An unsafe block", "fn note() -> u8 {\n    unsafe { std::hint::unreachable_unchecked() }\n}\n"),
    (
        "The macro of wasm-bindgen",
        "use uxide::web::wasm_bindgen::prelude::*;\n#[wasm_bindgen(wasm_bindgen = uxide::web::wasm_bindgen)]\npub fn note() {}\n",
    ),
];

/// Builds one address may ask for in a minute. The page asks by itself 5 seconds
/// after a change, so 12 times at most; the rest is for the button.
const EACH_MINUTE: usize = 24;
/// Questions to rust-analyzer: one or two for a letter that somebody types.
const QUESTIONS_EACH_MINUTE: usize = 600;

fn setting<T: std::str::FromStr>(name: &str, usual: T) -> T {
    std::env::var(name).ok().and_then(|value| value.parse().ok()).unwrap_or(usual)
}

/// Remembers when each address asked, and lets it ask so many times a minute.
#[derive(Default)]
struct Visitors<const MOST: usize>(Mutex<HashMap<IpAddr, Vec<Instant>>>);

impl<const MOST: usize> Visitors<MOST> {
    fn may_ask(&self, who: IpAddr) -> bool {
        let mut all = self.0.lock().unwrap_or_else(|broken| broken.into_inner());
        let recent = |time: &Instant| time.elapsed() < Duration::from_secs(60);
        all.retain(|_, times| times.iter().any(recent));
        let times = all.entry(who).or_default();
        times.retain(recent);
        if times.len() >= MOST {
            return false;
        }
        times.push(Instant::now());
        true
    }
}

fn page(editor: &str) -> String {
    let options: String = EXAMPLES.iter().map(|(name, _)| format!("<option>{name}</option>")).collect();
    let codes: String = EXAMPLES
        .iter()
        .map(|(name, code)| {
            let code = code.replace('&', "&amp;").replace('<', "&lt;");
            format!("<script type=\"text/plain\" data-example=\"{name}\">{code}</script>\n")
        })
        .collect();
    PAGE.replace("{{options}}", &options)
        .replace("{{examples}}", &codes)
        .replace("{{sheet}}", &sheet::html())
        .replace("{{editor}}", editor)
}

/// Everything that answers requests.
struct Playground {
    builder: Builder,
    monaco: Option<Monaco>,
    analyzer: Option<Arc<Analyzer>>,
    page: String,
    builds: Visitors<EACH_MINUTE>,
    questions: Visitors<QUESTIONS_EACH_MINUTE>,
}

fn answer(request: &Request, who: IpAddr, playground: &Playground) -> Answer {
    let Playground { builder, monaco, analyzer, page, builds, questions } = playground;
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
        ("GET", path) if path.starts_with("/monaco/") => {
            match monaco.as_ref().and_then(|monaco| monaco.file(&path["/monaco/".len()..])) {
                Some((kind, contents)) => Answer::for_ever(kind, contents),
                None => Answer::text(404, "There is nothing here."),
            }
        }
        ("POST", path) if path.starts_with("/ask/") => {
            let Some(analyzer) = analyzer else { return Answer::text(404, "There is no rust-analyzer here.") };
            if !questions.may_ask(who) {
                return Answer::text(429, "That was a lot of questions. Wait a minute.");
            }
            let code = std::str::from_utf8(&request.body).ok();
            match code.and_then(|code| analyzer.answer(&path["/ask/".len()..], code)) {
                Some(json) => Answer::json(&json),
                None => Answer::text(503, "rust-analyzer has no answer."),
            }
        }
        ("POST", "/format") => {
            if !questions.may_ask(who) {
                return Answer::text(429, "That was a lot of questions. Wait a minute.");
            }
            match std::str::from_utf8(&request.body).ok().and_then(|code| builder.format(code)) {
                Some(neat) => Answer::text(200, &neat),
                None => Answer::text(422, "This cannot be formatted yet."),
            }
        }
        ("POST", "/build") => {
            let Ok(code) = std::str::from_utf8(&request.body) else {
                return Answer::text(400, "The code is not UTF-8.");
            };
            // An app that is there already costs nothing.
            if let Some(id) = builder.ready(code) {
                return Answer::text(200, &format!("/run/{id}/"));
            }
            if !builds.may_ask(who) {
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
    let started = build::data_folder()
        .and_then(|data| Ok((Builder::new(&data, setting("PLAYGROUND_BUILDERS", 2))?, Monaco::new(&data))));
    let (builder, monaco) = match started {
        Ok(started) => started,
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
    };
    if let Err(error) = &monaco {
        eprintln!("The page has a plain field instead of the editor. {error}");
    }
    let analyzer = Analyzer::new(builder.analyzed.clone());
    if let Err(error) = &analyzer {
        eprintln!("The editor has no suggestions from rust-analyzer: {error}");
    }
    if std::env::args().nth(1).as_deref() == Some("check") {
        let mut failed = monaco.is_err();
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
        for (name, more) in REFUSED {
            match builder.build(&format!("{}\n{more}", EXAMPLES[0].1)) {
                // Not any mistake: the one of the rule that keeps it out.
                Err(Failure::Code(why)) if why.contains("-F unsafe-code") || why.contains("names `wasm_bindgen`") => {
                    println!("{name}: refused")
                }
                other => {
                    failed = true;
                    println!("{name} was not refused: {other:?}");
                }
            }
        }
        let code = "fn main() {\n    uxide::prelude::signal(1).upd\n}";
        let answer = analyzer.ok().and_then(|analyzer| analyzer.answer("completion/1/33", code));
        let knows = answer.is_some_and(|answer| answer.contains("update"));
        // A server that will run without it has no memory to try it either.
        let wanted = std::env::var_os("RUST_ANALYZER").is_none_or(|command| !command.is_empty());
        if wanted {
            println!("rust-analyzer {} Uxide", if knows { "knows" } else { "does not know" });
        }
        // Otherwise the first press of the button would change them.
        for (name, code) in EXAMPLES {
            if builder.format(code).as_deref() != Some(*code) {
                failed = true;
                println!("{name}: not formatted, or `uxide fmt` does not work");
            }
        }
        std::process::exit((failed || wanted && !knows).into());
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
    let playground = Arc::new(Playground {
        builder,
        page: page(&monaco.as_ref().map_or(String::new(), |_| Monaco::address())),
        monaco: monaco.ok(),
        analyzer: analyzer.ok(),
        builds: Visitors::default(),
        questions: Visitors::default(),
    });
    for connection in listener.incoming().flatten() {
        let playground = playground.clone();
        std::thread::spawn(move || {
            let Ok(peer) = connection.peer_addr() else { return };
            http::serve(connection, |request| {
                let who = request.forwarded.filter(|_| proxy).unwrap_or(peer.ip());
                answer(request, who, &playground)
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_may_not_build_without_end() {
        let visitors = Visitors::<EACH_MINUTE>::default();
        let (one, other) = ([1, 1, 1, 1].into(), [2, 2, 2, 2].into());
        assert!((0..EACH_MINUTE).all(|_| visitors.may_ask(one)));
        assert!(!visitors.may_ask(one));
        assert!(visitors.may_ask(other));
    }

    #[test]
    fn code_of_an_example_cannot_end_the_script_it_is_in() {
        let page = page("");
        assert!(!page.contains("{{"));
        assert_eq!(page.matches("<script type=\"text/plain\"").count(), EXAMPLES.len());
    }
}
