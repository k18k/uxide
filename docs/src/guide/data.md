# Data from a server

This page shows how to load data from a server with `query`, how to change it with `mutation` in a form, and how to set what every request needs.

Types of the data take `#[derive(Uxv)]` of [uxv](https://docs.rs/uxv), which `uxide new` puts into your app. An answer is read as it comes: a new field that your type does not know is ignored, and [rules](server.md#the-input-is-checked) do not run. You do not need an async runtime or an HTTP crate. To await requests in a handler, see [Async code](async.md). If the server is yours and in Rust too, [call it like functions](server.md) instead; this page is for all others.

## Reading

`query` fetches, decodes and caches an answer under a key:

```rust
use uxv::Uxv;
use uxide::headless::Headless;
use uxide::prelude::*;

#[derive(Clone, PartialEq, Uxv)]
struct Post {
    title: String,
}

#[component]
fn Posts() -> impl IntoView {
    let posts = query::<Vec<Post>>("posts", || Request::get("https://example.com/posts"));

    ux! {
        View {
            match posts.get() {
                Load::Loading => { Spinner {} }
                Load::Failed(error) => { Text { color: Color::Danger, "{error}" } }
                Load::Ready(posts) => {
                    for post in posts.clone() {
                        Text { text: post.title }
                    }
                }
            }
        }
    }
}

let app = Headless::mount(Posts);
app.respond("https://example.com/posts", Ok((200, r#"[{"title": "First"}]"#)));
assert_eq!(app.texts(), ["First"]);
```

- Components that use the same key share one request and one answer.
- A screen opened later shows the cached answer at once and refreshes it in the background.
- Put everything the request depends on into the key: `format!("post/{id}")`.

`posts.refetch()` fetches again, and `posts.fetching()` tells whether a request is on its way.

The cache is in the memory of the app: after a new start it is empty, and without a connection `get` then gives `Load::Failed`. Keep what has to be there offline in [`storage`](device.md#storage) or in a [database](database.md).

## Options

```rust
use uxide::prelude::*;

# #[component]
# fn Rates() -> impl IntoView {
let rates = query_options::<Vec<f64>>(
    "rates",
    QueryOptions::new()
        .stale_time(60_000)      // do not ask again for a minute
        .refetch_every(300_000)  // refresh every five minutes while shown
        .retries(2),             // try twice more before giving up
    || Request::get("https://example.com/rates"),
);
# let _ = rates;
# ux! { Text { "Rates" } }
# }
# uxide::headless::Headless::mount(Rates);
```

When the key depends on a signal, such as a search text, use `query_with`: it takes closures and switches to the other key's data when the signal changes. The first example about [testing](testing.md) is a search with it.

## Changing

`mutation` describes a request that changes something:

```rust
use uxv::Uxv;
use uxide::prelude::*;

#[derive(Uxv)]
struct NewPost {
    title: String,
}

#[derive(Uxv)]
struct Created {
    id: u32,
}

#[component]
fn AddPost() -> impl IntoView {
    let title = signal(String::new());
    let add = mutation(|title: &String| {
        Request::post("https://example.com/posts").json(&NewPost { title: title.clone() })
    });

    ux! {
        View {
            TextInput { value: title, placeholder: "Title" }
            Button {
                disabled: move || add.pending(),
                on_click: move || {
                    add.run_then(title.get(), move |created: Created| {
                        invalidate("posts");
                        alert("Saved", &format!("Post {}", created.id));
                    });
                },
                "Save"
            }
            if let Some(error) = add.error() {
                Text { color: Color::Danger, "{error}" }
            }
        }
    }
}

let app = uxide::headless::Headless::mount(AddPost);
app.type_text("Title", "Hello");
app.click("Save");
app.respond("https://example.com/posts", Ok((201, r#"{"id": 7}"#)));
assert_eq!(app.dialogs(), ["Saved: Post 7"]);
```

### More than one step

Signing in is a request, and then a token to keep and an account to store. `mutation_async` takes async code for that, and gives the same `pending()` and `error()`. Since 0.6.

```rust
use uxide::prelude::*;

#[component]
fn SignIn() -> impl IntoView {
    let (name, password) = (signal(String::new()), signal(String::new()));
    let sign_in = mutation_async(async |(name, password): (String, String)| {
        let token: String = Request::post("/login").json(&(name, password)).fetch().await?;
        Secrets::set("token", token).or(|| ()).await;
        Ok(())
    });

    ux! {
        View {
            TextInput { value: name, placeholder: "Name" }
            TextInput { value: password, placeholder: "Password", secure: true }
            if let Some(error) = sign_in.error() {
                Text { color: Color::Danger, "{error}" }
            }
            Button {
                disabled: move || sign_in.pending(),
                on_click: move || sign_in.run((name.get(), password.get())),
                "Sign in"
            }
        }
    }
}
# let app = uxide::headless::Headless::mount(SignIn);
# app.click("Sign in");
# app.respond("/login", Ok((401, "")));
# assert_eq!(app.texts(), ["The server answered 401"]);
```

- A second tap does nothing while it is at work, and it goes on when the screen closes.
- `run_then(input, |answer| …)` gets what the code returns.
- For a procedure of your own [server](server.md) there is `rpc::mutation(api::account::sign_in)`. It keeps the type of the error too.

### What is on the screen

`invalidate("posts")` marks every key that starts with `posts` as out of date; what is on the screen is fetched again. To show a change before the server confirms it, write it into the cache with `set_query_data`.

## Settings for every request

```rust
use uxide::prelude::*;

let token = "secret";
http::set_base_url("https://api.example.com/v1");
http::set_header("Authorization", Some(&format!("Bearer {token}")));

let request = Request::get("/todos"); // https://api.example.com/v1/todos
```

The headers go only to the server of the base address. A request to another one, such as a payment provider, is sent without them; give it its own with `.header(…)`. An app without a base address sends them everywhere. Since 0.2; before, they went to every server.

After signing out, remove the header with `http::set_header("Authorization", None)` and forget the answers with `uxide::clear_cache()`.

On the web, the server must allow requests from your site (CORS), as with any web app. For WebSockets and uploads see [Live connections and large files](network.md).

## Stopping a request

`Request::start` sends a request like `send`, and returns a `Sending`. After its `cancel()` the closure never runs, for a report that takes long or an answer that nobody waits for any more. Since 0.5.

```rust
use uxide::prelude::*;

# let app = uxide::headless::Headless::mount(|| "");
let sending = Request::get("https://example.com/report").start(|answer| println!("{answer:?}"));
sending.cancel();
```

iOS, macOS and Linux close the connection. Android and the web let the request end and throw the answer away. The server may have done its work in any case.

## Headers of an answer

`Request::send` hands over the whole answer, with its status and headers. This one says how long the server asks to wait. Since 0.1.2.

```rust
use uxide::prelude::*;

#[component]
fn Sync() -> impl IntoView {
    let status = signal(String::new());
    let sync = move || {
        Request::get("https://example.com/invoices").send(move |answer| {
            status.set(match answer {
                Ok(answer) if answer.status == 429 => {
                    format!("Try again in {} s", answer.header("Retry-After").unwrap_or("60"))
                }
                Ok(_) => "Done".into(),
                Err(error) => error,
            });
        });
    };
    ux! { View { Button { on_click: sync, "Load" } Text { text: status } } }
}

use uxide::headless::Headless;
let app = Headless::mount(Sync);
app.click("Load");
app.respond_with("https://example.com/invoices", Response::new(429).with_header("Retry-After", "120"));
assert_eq!(app.texts(), ["Try again in 120 s"]);
```

A browser shows a page only the headers that the server names in `Access-Control-Expose-Headers`.
