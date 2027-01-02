//! What needs a server: the one in `main.rs` of this example.

use uxide::prelude::*;
use uxide::rpc::{self, mutation, query, subscription};

use crate::About;
use crate::api::{self, Booking, taps::Fruit};
use crate::checks::{Absent, Card, Said};

pub const ROWS: &[&str] = &[
    "`Request`, `query`",
    "`Sending::cancel` closes the connection",
    "`rpc::query`, `rpc::mutation`",
    "`rpc::subscription`",
    "`socket`",
    "Downloads and uploads of large files",
    "`sign_in`",
    "`sign_in_at`",
    "Sign in with Apple",
    "`WebView`",
];

/// An address of `files.rs`.
fn file(path: &str) -> String {
    format!("{}{path}", env("FILES_URL").unwrap_or(app_value!("server").into()))
}

#[component]
pub fn Server() -> impl IntoView {
    ux! {
        Card {
            row: ROWS[0],
            how: "An answer of the server. Turn on flight mode and ask again: it says why it failed.",
            Ask {}
        }
        Card { row: ROWS[1], how: "The server would answer after twenty seconds. Stop ends the wait at once.", Slow {} }
        Card {
            row: ROWS[2],
            how:
                "Book \"One\": only the server knows that it is taken, and says so at the field. Any other name works.",
            Table {}
        }
        Card {
            row: ROWS[3],
            how: "Open this page on a second device: a tap on one is seen on both at once. After flight mode they go on.",
            Shared {}
        }
        Card {
            row: ROWS[4],
            how: "The server sends back what you write. After flight mode the line opens again by itself.",
            Echo {}
        }
        Card { row: ROWS[5], how: "Ten megabytes down, and the same file up again. The bar moves.", Large {} }
        Card {
            row: ROWS[6],
            how: "A page of our server opens over the app, signs in a guest, and closes by itself.",
            SignedIn {}
        }
        Card { row: ROWS[7], how: "The same page, opened by an address that the app has made itself.", Address {} }
        Card {
            row: ROWS[8],
            how: "The sheet of Apple opens. Needs the team of a paid account, and two lines in uxide.toml that wait there.",
            Apple {} else { Absent {} }
        }
        Card { row: ROWS[9], how: "A small web page in the app. Each of them hears what the other one says.", Web {} }
    }
}

#[component]
fn Ask() -> impl IntoView {
    let health =
        query_async(|| "health".into(), QueryOptions::new(), async || Ok(Request::get(file("/health")).await?.text()));
    ux! {
        match health.get() {
            Load::Loading => { Spinner {} }
            Load::Failed(error) => { Text { color: Color::Danger, "{error}" } }
            Load::Ready(text) => { Text { "The server says: {text}" } }
        }
        Button { on_click: move || health.refetch(), "Ask again" }
    }
}

#[component]
fn Slow() -> impl IntoView {
    let (said, sending) = (signal(String::new()), signal(None::<Sending>));
    let start = move || {
        said.set("Waiting…".into());
        let done =
            move |answer: Result<Response, String>| said.set(answer.map_or_else(|error| error, |answer| answer.text()));
        sending.set(Some(Request::get(file("/files/slow")).start(done)));
    };
    let stop = move || {
        if let Some(running) = sending.get() {
            running.cancel();
            sending.set(None);
            said.set("Stopped".into());
        }
    };
    ux! {
        Row { gap: 12, Button { on_click: start, "Start" } Button { on_click: stop, "Stop" } }
        Said { text: said }
    }
}

#[component]
fn Table() -> impl IntoView {
    let hello = query(|| api::hello("kitchen".into()));
    let form = form::<Booking>();
    ux! {
        match hello.get() {
            Load::Loading => { Spinner {} }
            Load::Failed(error) => { Text { color: Color::Danger, "{error}" } }
            Load::Ready(hello) => { Text { text: hello.text } }
        }
        Form { form: form, on_submit: api::book, on_done: |text: String| alert("Booked", &text), "Book" }
    }
}

#[component]
fn Shared() -> impl IntoView {
    let taps = query(api::taps::all);
    let tap = mutation(api::taps::tap);
    let live =
        subscription(api::taps::changed, move |_| invalidate(api::taps::all)).on_start(|| invalidate(api::taps::all));
    let add = move |fruit: Fruit| move || tap.run(fruit).then(|_| ());
    let count = move |of: fn(&api::taps::Taps) -> u32| match taps.get() {
        Load::Ready(taps) => of(&taps).to_string(),
        _ => "…".into(),
    };
    ux! {
        Row {
            gap: 10,
            wrap: true,
            Button {
                on_click: add(Fruit::Apple),
                text: move || format!("🍎 {}", count(|taps| taps.apples)),
                label: "Apples",
            }
            Button {
                on_click: add(Fruit::Banana),
                text: move || format!("🍌 {}", count(|taps| taps.bananas)),
                label: "Bananas",
            }
            Button {
                on_click: add(Fruit::Cherry),
                text: move || format!("🍒 {}", count(|taps| taps.cherries)),
                label: "Cherries",
            }
        }
        Text { color: Color::SecondaryText, text: move || if live.is_open() { "Listening" } else { "Not connected" } }
    }
}

#[component]
fn Echo() -> impl IntoView {
    let (text, heard) = (signal(String::from("Hello")), signal(String::new()));
    let line =
        socket_text(file("/socket").replacen("http", "ws", 1), move |message| heard.set(format!("Back: {message}")));
    ux! {
        TextInput { value: text, placeholder: "A message" }
        Row {
            gap: 12,
            align: Align::Center,
            Button {
                disabled: move || !line.is_open(),
                on_click: move || {
                    line.send_text(text.get());
                },
                "Send"
            }
            Text { color: Color::SecondaryText, text: move || if line.is_open() { "Open" } else { "Closed" } }
        }
        Said { text: heard }
    }
}

#[component]
fn Large() -> impl IntoView {
    let (done, said) = (signal(0.0), signal(String::new()));
    let down = signal(None::<PickedFile>);
    let show = move |progress: uxide::transfers::Progress| done.set(progress.fraction().unwrap_or_default());
    let load = move || {
        Request::get(file("/files/download")).download("kitchen.bin", show, move |result| match result {
            Ok(file) => {
                said.set(format!("Here: {} bytes", format::number(file.size)));
                down.set(Some(file));
            }
            Err(reason) => said.set(reason),
        });
    };
    let back = move || {
        let Some(own) = down.get() else { return };
        Request::put(file("/files/upload")).upload(&own, show, move |answer| {
            said.set(answer.map_or_else(|reason| reason, |answer| format!("The server has counted: {}", answer.text())))
        });
    };
    ux! {
        ProgressBar { value: done, label: "Done" }
        Row {
            gap: 12,
            Button { on_click: load, "Download" }
            Button { disabled: move || down.get().is_none(), on_click: back, "Upload again" }
        }
        Said { text: said }
    }
}

/// Where the page to sign in leads back to: an address of this app on a phone, of the page in a browser,
/// and of a program that listens for a moment on a computer.
fn back(origin: &str) -> String {
    if cfg!(target_family = "wasm") {
        format!("{origin}/")
    } else if cfg!(any(target_os = "ios", target_os = "android")) {
        "kitchensink://signed-in".into()
    } else {
        "http://127.0.0.1:8795/".into()
    }
}

#[component]
fn SignedIn() -> impl IntoView {
    let (said, origin) = (signal(String::new()), use_context::<About>().origin);
    let enter = async move || {
        let provider = OAuth::new(file("/oauth/authorize"), "kitchen-sink").redirect(back(&origin.get()));
        let code = match sign_in(provider).await {
            Ok(code) => code,
            Err(reason) => return said.set(reason.to_string()),
        };
        match code.exchange(file("/oauth/token")).await {
            Err(reason) => said.set(reason),
            Ok(tokens) => {
                let asked = api::me().header("Authorization", &format!("Bearer {}", tokens.access)).await;
                said.set(
                    asked.map_or_else(|error: rpc::Failed<_>| error.to_string(), |name| format!("Signed in: {name}")),
                );
            }
        }
    };
    ux! { Button { on_click: async move || enter().await, "Sign in" } Said { text: said } }
}

#[component]
fn Address() -> impl IntoView {
    let (said, origin) = (signal(String::new()), use_context::<About>().origin);
    let enter = async move || {
        let back = back(&origin.get());
        let address = format!("{}?state=by-hand&redirect_uri={back}", file("/oauth/authorize"));
        said.set(match sign_in_at(address, back).await {
            Ok(last) => format!("Came back: {last}"),
            Err(reason) => reason.to_string(),
        });
    };
    ux! { Button { on_click: async move || enter().await, "Open the address" } Said { text: said } }
}

#[component(ios, mac)]
fn Apple() -> impl IntoView {
    let said = signal(String::new());
    let enter = async move || {
        let nonce = match api::nonce().await {
            Ok(nonce) => nonce,
            Err(error) => return said.set(error.to_string()),
        };
        said.set(match uxide::sign_in::AppleSignIn::ask(nonce).await {
            // Who it is stays here.
            Ok(Some(_)) => "Signed in".into(),
            Ok(None) => "Closed".into(),
            Err(reason) => reason,
        });
    };
    ux! { Button { on_click: async move || enter().await, "Continue with Apple" } Said { text: said } }
}

#[component]
fn Web() -> impl IntoView {
    const PAGE: &str = "<body style='font:17px system-ui;margin:12px;background:#fff;color:#111'>\
        <button onclick=\"uxide.post('Hello from the page')\">Tell the app</button> <span id=heard></span>\
        <script>addEventListener('uxide', event => heard.textContent = event.detail)</script>";
    let (page, said) = (web_page(), signal(String::new()));
    ux! {
        WebView {
            page: page,
            html: PAGE,
            height: 90,
            on_message: move |text: String| said.set(format!("The page says: {text}")),
        }
        Button { on_click: move || page.post("Hello from the app"), "Tell the page" }
        Said { text: said }
    }
}
