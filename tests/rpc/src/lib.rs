//! Calls every procedure once, and counts what it hears.

use uxide::prelude::*;
use uxide::rpc::{self, mutation, query, subscription};

pub mod api;

const STEP: u32 = 2;

#[component]
fn App() -> impl IntoView {
    let found = query(|| api::unlock("a word".into()));
    let write = mutation(api::write);
    let rename = mutation(api::rename);
    ux! {
        ScrollView {
            padding: 16,
            gap: 12,
            match found.get() {
                Load::Loading => { Text { "Asking" } }
                Load::Failed(error) => { Text { "{error}" } }
                Load::Ready(number) => { Text { "Open: {number}" } }
            }
            Button {
                disabled: write.is_running(),
                on_click: move || write.run("Hello".into()).then(|result| match result {
                    Ok(text) => alert("Written", &text),
                    Err(rpc::Failed::Refused(never)) => match never {},
                    Err(other) => alert("Not written", &other),
                }),
                "Write"
            }
            Button { on_click: move || rename.run(api::Name { name: "Ada".into() }).then(|_| ()), "Rename" }
            Numbers {}
        }
    }
}

/// Is content when no number was lost although the connection was, several times.
#[component]
fn Numbers() -> impl IntoView {
    let (last, count, lost) = (signal(None::<u32>), signal(0), signal(0));
    let (starts, opened) = (signal(0), signal(0));
    let numbers = subscription(
        || api::numbers(STEP),
        move |number| {
            if last.get_untracked().is_some_and(|last| last + STEP != number) {
                lost.update(|lost| *lost += 1);
            }
            last.set(Some(number));
            count.update(|count| *count += 1);
        },
    )
    .on_start(move || starts.update(|starts| *starts += 1));
    effect(move || {
        if numbers.is_open() {
            opened.update(|opened| *opened += 1);
        }
    });
    let is_fine = move || count.get() >= 50 && opened.get() >= 3 && lost.get() == 0 && starts.get() == 1;
    ux! {
        View {
            gap: 12,
            Text { "Numbers {count}, connections {opened}, lost {lost}, starts {starts}" }
            Text { text: move || if is_fine() { "All numbers are here" } else { "Listening" } }
            if let Some(error) = numbers.error() { Text { "Refused: {error}" } }
            Button {
                on_click: move || {
                    http::set_header("Authorization", None);
                    numbers.reopen();
                },
                "Sign out"
            }
        }
    }
}

#[uxide::main(ios, android, web, mac)]
fn main() {
    http::set_base_url(&env("API_URL").unwrap_or("http://127.0.0.1:8791".into()));
    http::set_header("Authorization", Some("Bearer Ada"));
    uxide::launch(App);
}

// With the server beside it: scripts/rpc.sh web. A plain `cargo test` has no network.
#[cfg(any(target_os = "ios", target_os = "android", target_family = "wasm"))]
#[uxide::tests]
mod tests {
    use uxide::testing::Driver;

    async fn a_subscription_loses_nothing_with_its_connections(app: Driver) {
        for _ in 0..30 {
            if app.texts().await.iter().any(|text| text.contains("All numbers are here")) {
                break;
            }
            uxide::sleep(1000).await;
        }
        app.see("All numbers are here").await;
        app.tap("Sign out").await;
        app.see("Refused: Sign in first").await;
    }
}

#[cfg(all(test, not(any(target_os = "ios", target_os = "android", target_family = "wasm"))))]
mod together {
    use uxide::headless::Headless;
    use uxide::prelude::*;

    use super::{App, api};

    #[test]
    fn the_server_has_what_the_app_leaves_out() {
        http::set_header("Authorization", Some("Bearer Ada"));
        let app = Headless::mount(App);
        let server = api::router(api::context::App::start());
        app.click("Write");
        app.answer_from(&server);
        assert_eq!(app.dialogs(), ["Written: Ada Hello MARK-function"]);
        assert_eq!(app.texts()[0], "The server refused this");
    }
}
