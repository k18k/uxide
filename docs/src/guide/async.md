# Async code

This page shows how to write code that waits: for the user, a server, native code or a long computation. Since 0.1.2.

In `ux!` a handler can be async. The code reads from top to bottom, also when it waits for the user, the server or the phone:

```rust
use uxide::prelude::*;

#[component]
fn Delete(id: u32) -> impl IntoView {
    let status = signal(String::new());
    ux! {
        View {
            Button {
                on_click: async move || {
                    if !Dialog::new("Delete it?").action("Delete").destructive().await {
                        return;
                    }
                    match Request::delete(format!("https://example.com/things/{id}")).await {
                        Ok(_) => pop(),
                        Err(error) => status.set(error),
                    }
                },
                "Delete"
            }
            Text { "{status}" }
        }
    }
}

let app = uxide::headless::Headless::mount(|| ux! { Delete { id: 7_u32 } });
app.click("Delete");
app.answer_dialog(true);
app.respond("https://example.com/things/7", Err("No connection"));
assert_eq!(app.texts(), ["No connection"]);
```

While such a handler waits, another tap on the same element does nothing. So two quick taps do not delete, send or create something twice. This is so for `on_click`, `on_long_press` and `on_submit`; the element does not look different, so show with a signal of yours that something takes longer. Where every tap counts, start a task for each: `on_click: move || spawn(like(id))`. Since 0.10.

There is no runtime to add or to start. Everything runs on the main thread between two events, so signals work as anywhere else, and the screen never stands still while code waits. Everything that takes a callback still does; use what reads better.

## What can be awaited

| | Gives |
|---|---|
| `Request::get(url).await` | `Result<Response, String>` |
| `Request::get(url).fetch::<Todo>().await` | `Result<Todo, String>`, from JSON |
| `Dialog::new("Sure?").await` | `true` if the user confirms |
| `sleep(500).await` | Nothing, after so many milliseconds |
| `background(\|\| work()).await` | What `work` returns; see [long computations](#long-computations) |
| `background_job(work, input).await` | The same, with progress, also beside the page of a browser. Since 0.2. |
| `next_frame().await` | The time of the next frame. Since 0.2. |
| `Secrets::get("token").or(\|\| None).await` | The answer of [native code](modules.md), also your own |
| `answer(\|done\| pick_photo(done)).await` | What any function gives to its callback, or `None` if the user closes it |

Outside of a handler, `spawn` starts async code. In the body of a component it stops when the component leaves the screen:

```rust
use uxide::prelude::*;

#[component]
fn Countdown() -> impl IntoView {
    let left = signal(3);
    spawn(async move {
        while left.get() > 0 {
            sleep(1_000).await;
            left.update(|left| *left -= 1);
        }
    });
    ux! { Text { "{left}" } }
}

let app = uxide::headless::Headless::mount(Countdown);
app.advance(2_000);
assert_eq!(app.texts(), ["1"]);
```

- Started by a handler, code runs to its end even if the screen is gone by then, like a request with a callback.
- Signals, effects and other tasks that the code creates go away with the component too, also those after an `await`. Until 0.10.0 those after an `await` stayed.
- An effect does not depend on the signals that async code in it reads. Read them before `spawn`.
- Two requests run at the same time when both are started with `fetch` before the first `await`.

## Queries

`query_async` is a [query](data.md) with async code in place of one request. It has the same cache, refreshing and retries:

```rust
use uxide::prelude::*;

#[component]
fn Balance() -> impl IntoView {
    let balance = query_async(|| "balance".to_string(), QueryOptions::new(), async || {
        let income = Request::get("https://example.com/income").fetch::<f64>();
        let costs = Request::get("https://example.com/costs").fetch::<f64>();
        Ok(income.await? - costs.await?)
    });
    ux! {
        match balance.get() {
            Load::Loading => { Spinner {} }
            Load::Failed(error) => { Text { "{error}" } }
            Load::Ready(balance) => { Text { "{balance:.2}" } }
        }
    }
}
# let app = uxide::headless::Headless::mount(Balance);
# app.respond("https://example.com/income", Ok((200, "10")));
# app.respond("https://example.com/costs", Ok((200, "4.5")));
# assert_eq!(app.texts(), ["5.50"]);
```

## Long computations

`background` runs a computation on a thread of its own on iOS and Android. Move values into it and out of it; signals stay on the main thread:

```rust
use uxide::prelude::*;

async fn find(words: Signal<Vec<String>>, text: String, found: Signal<usize>) {
    let words = words.get();
    found.set(background(move || words.iter().filter(|word| word.contains(&text)).count()).await);
}
```

They share as many threads as the device has cores. A closure cannot leave the one thread that a browser gives an app: there the screen is drawn once more and then waits until the computation is done. `background_job` works in browsers too, in a [worker](https://developer.mozilla.org/en-US/docs/Web/API/Web_Workers_API). It also says how far it is, and ends with the screen that waits for it. Since 0.2: `background_job`.

```rust
use uxide::prelude::*;

fn count_words(job: &Job<usize>, pages: Vec<String>) -> usize {
    let mut words = 0;
    for (index, page) in pages.iter().enumerate() {
        if job.is_cancelled() {
            break;
        }
        words += page.split_whitespace().count();
        job.report(index + 1);
    }
    words
}

#[component]
fn Words(pages: Vec<String>) -> impl IntoView {
    let (read, words) = (signal(0), signal(None));
    let all = pages.len();
    spawn(async move {
        words.set(background_job(count_words, pages).on_report(move |pages| read.set(pages)).await);
    });
    ux! {
        View {
            Text { "{read} of {all} pages" }
            if let Some(words) = words.get() { Text { "{words} words" } }
        }
    }
}

let pages = vec!["One two".to_string(), "three".to_string()];
let app = uxide::headless::Headless::mount(move || ux! { Words { pages: pages } });
assert_eq!(app.texts(), ["2 of 2 pages", "3 words"]);
```

- The work is a function, or a closure that captures nothing. What it needs is its second argument; a function without reports takes `&Job<()>`.
- Input, reports and result need `Serialize` and `Deserialize`, because a browser's worker has a memory of its own and gets them as JSON. On iOS and Android nothing is copied. Hand over large data in one piece, not in thousands of reports.
- Reports arrive on the main thread, together once for a frame, so a loop may report as often as it likes.
- `.await` gives `None` if the work was stopped: by `job.stopper().stop()`, or because the code that waited for it has gone. In a browser the worker ends at once; on a phone the function has to look at `is_cancelled()`.
- A page that forbids workers in its `Content-Security-Policy` (`worker-src` needs `blob:`) does the work on its one thread.

## Once for each frame

`on_frame` runs before each new frame for as long as its component is there: for physics, a game, a chart that moves. `next_frame().await` waits for one. See [motion](motion.md#frame-by-frame). Since 0.2.

## Your own runtime

Uxide needs no runtime, but it does not stand in the way of one. Futures from any crate can be awaited, and may be woken from any thread. Some crates also want to run *inside* their runtime: `reqwest`, `tokio::time` and most SDKs want tokio. Tell Uxide about it once:

```rust,ignore (needs the crate tokio)
struct Tokio(tokio::runtime::Runtime);

impl uxide::Runtime for Tokio {
    /// Every task of the app goes on in here.
    fn enter(&self, run: &mut dyn FnMut()) {
        let _inside = self.0.enter();
        run();
    }

    /// `background` uses tokio's threads. Leave this out to keep Uxide's own.
    fn background(&self, work: Box<dyn FnOnce() + Send>) {
        self.0.spawn_blocking(work);
    }
}

#[uxide::main(ios, android, web)]
fn main() {
    uxide::set_runtime(Tokio(tokio::runtime::Runtime::new().unwrap()));
    uxide::launch(App);
}
```

From then on, async handlers and `spawn` can use both worlds:

```rust,ignore (needs the crates tokio and reqwest)
use uxide::prelude::*;

#[component]
fn Page() -> impl IntoView {
    let text = signal(String::new());
    ux! {
        Button {
            on_click: async move || {
                // On a thread of tokio; the answer comes back to the main thread.
                let page = tokio::spawn(async { reqwest::get("https://example.com").await?.text().await });
                match page.await {
                    Ok(Ok(page)) => text.set(page),
                    _ => text.set("No connection".to_string()),
                }
            },
            "Load"
        }
        Text { text: text }
    }
}
```

The code itself stays on the main thread, because signals live there. What should run elsewhere goes into `tokio::spawn` or `background`. In a browser there is no tokio runtime with threads: there, crates use the browser's own, and `spawn` runs their futures.

### `reqwest` on Android

Since 0.13, `reqwest` asks the system whether a certificate is right. On Android that needs Java code, which is not in the app, so the first `https` address panics with "Expect rustls-platform-verifier to be initialized". `http://localhost` works, so it shows only with a real server. Bring a list of authorities along instead:

```toml
[target.'cfg(target_os = "android")'.dependencies]
webpki-root-certs = "1"
```

```rust,ignore (needs the crates reqwest and webpki-root-certs)
fn client() -> reqwest::Result<reqwest::Client> {
    let client = reqwest::Client::builder();
    #[cfg(target_os = "android")]
    let client = {
        let authorities = webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter();
        let authorities = authorities.map(|authority| reqwest::Certificate::from_der(authority));
        client.tls_certs_only(authorities.collect::<reqwest::Result<Vec<_>>>()?)
    };
    client.build()
}
```

Such a client does not know the authorities that a company has installed on its phones, and a new list comes only with a new version of the app. Uxide's own [`Request`](data.md) uses the system and needs none of this.

## Back to the main thread

An SDK with threads of its own can hand values over at any time. `main_thread()` gives a handle that goes to any thread:

```rust
use uxide::prelude::*;

#[component]
fn Messages() -> impl IntoView {
    let messages = signal(Vec::<String>::new());
    let ui = main_thread();
    std::thread::spawn(move || {
        // …wait for a message…
        let message = "Hello".to_string();
        ui.run(move || messages.update(|messages| messages.push(message)));
    });
    ux! { View { for message in messages.get() { Text { "{message}" } } } }
}
# let app = uxide::headless::Headless::mount(Messages);
# while app.texts().is_empty() { std::thread::yield_now(); app.advance(1); }
```

No timer has to look for news. In a test, `app.advance(0)` delivers what has arrived.
