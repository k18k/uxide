# The RPC server: one set of types for app and server

This page shows the server that Uxide has built in: how an app calls it like a function (RPC), with one description of the addresses and their types for both, and how to run it. Since 0.1.2; layers, errors with types, groups, limits and streams since 0.4.

If your app has a server of its own in Rust, this is the way to write it: there is no other framework to choose, and no request to write by hand. A renamed field stops both from compiling until they know the new name, and so does an endpoint that the server has forgotten.

- [The description](#the-description) says what there is, [the app](#the-app) calls it, and [the server](#the-server) answers.
- [On the network](#on-the-network) puts the server there: `uxide::server::run_blocking(service(), "127.0.0.1:8080")`.
- `uxide new my-app --template server` makes a project with all of it.

## The description

```rust
use uxide::endpoints;

#[endpoints]
pub mod api {
    use serde::{Deserialize, Serialize};
    use uxide::endpoint;

    #[derive(Clone, PartialEq, Serialize, Deserialize)]
    pub struct Todo {
        pub id: u32,
        pub title: String,
    }

    #[endpoint(GET, "/todos/{id}")]
    pub fn todo(id: u32) -> Todo;

    #[endpoint(GET, "/todos")]
    pub fn todos(open_only: bool, word: Option<String>) -> Vec<Todo>;

    #[endpoint(POST, "/todos")]
    pub fn add_todo(title: String) -> Todo;
}
# assert_eq!(api::todos(true, None).key(), "/todos?open_only=true");
```

`#[endpoints]` is what makes the compiler look for a forgotten one; see [the server](#the-server). Since the next version. In a file of its own, `api.rs`, call the module something else and hand its content on, since Rust lets no attribute see into another file: `pub use described::*;` and `#[endpoints] mod described { … }`.

Arguments that are not in the address go into the query of a `GET` or `DELETE`, and into a JSON body for `POST`, `PUT` and `PATCH`. A `None` is left out.

## The app

Call the function and await it, or load it with `query_endpoint`:

```rust
# mod api {
#     use serde::{Deserialize, Serialize};
#     use uxide::endpoint;
#     #[derive(Clone, PartialEq, Serialize, Deserialize)]
#     pub struct Todo { pub id: u32, pub title: String }
#     #[endpoint(GET, "/todos")]
#     pub fn todos(open_only: bool, word: Option<String>) -> Vec<Todo>;
#     #[endpoint(POST, "/todos")]
#     pub fn add_todo(title: String) -> Todo;
# }
use api::{add_todo, todos};
use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    http::set_base_url("https://api.example.com");
    let (title, open_only) = (signal(String::new()), signal(false));
    let all = query_endpoint(move || todos(open_only.get(), None)); // a query, like `query`

    ux! {
        View {
            TextInput { value: title, placeholder: "What is there to do?" }
            Button {
                on_click: async move || match add_todo(title.get()).await {
                    Ok(_) => invalidate("/todos"),
                    Err(error) => alert("Not added", &error),
                },
                "Add"
            }
            if let Load::Ready(all) = all.get() {
                for todo in all { Text { text: todo.title } }
            }
        }
    }
}
# let app = uxide::headless::Headless::mount(App);
# app.respond("https://api.example.com/todos?open_only=false", Ok((200, r#"[{"id": 1, "title": "Buy bread"}]"#)));
# assert_eq!(app.texts(), ["Buy bread"]);
```

The key of the query is the address with its values, such as `/todos/7`, so `invalidate("/todos")` refreshes everything under it. `query_endpoint_with` takes [options](data.md#options). `add_todo(…).send(|result| …)` works without async code, and `mutation_endpoint(add_todo)` sends one [change](data.md#changing) at a time and says whether it is at work.

The types have names too: `AnswerOf<add_todo>` is a `Todo`, and `ErrorOf<…>` the error, if the description has one.

## The server

The same names have the other side. `serve_in` takes a **layer**, which says who may call the endpoint, and what answers it:

```rust
# #[uxide::endpoints]
# mod api {
#     use serde::{Deserialize, Serialize};
#     use uxide::endpoint;
#     #[derive(Clone, PartialEq, Serialize, Deserialize)]
#     pub struct Todo { pub id: u32, pub title: String }
#     #[endpoint(GET, "/todos/{id}")]
#     pub fn todo(id: u32) -> Todo;
#     #[endpoint(POST, "/todos")]
#     pub fn add_todo(title: String) -> Todo;
# }
// server.rs
use std::sync::{Arc, Mutex};

use api::{Handlers, Todo, add_todo, todo};
use uxide::{Layer, Next, Refusal, Request, Response, Service};

/// What every handler needs: here a list, for you a database.
#[derive(Clone, Default)]
struct Shop {
    todos: Arc<Mutex<Vec<Todo>>>,
}

/// Who is asking.
struct Session {
    shop: Shop,
    user: String,
}

async fn require_session(shop: Shop, request: &Request, next: Next<Session>) -> Response {
    match request.bearer() {
        Some("ada's token") => next.run(Session { shop, user: "Ada".into() }).await,
        _ => Refusal::new(401, "Sign in first").into(),
    }
}

pub fn service() -> Service {
    let public = Layer::with(Shop::default());
    let signed_in = public.step(require_session);

    Handlers {
        todo: todo::serve_in(&public, async |shop, id| {
            let todos = shop.todos.lock().unwrap();
            todos.iter().find(|todo| todo.id == id).cloned().ok_or(Refusal::new(404, "This todo is gone"))
        }),
        add_todo: add_todo::serve_in(&signed_in, async |session, title: String| {
            let mut todos = session.shop.todos.lock().unwrap();
            let todo = Todo { id: todos.len() as u32 + 1, title: format!("{title} ({})", session.user) };
            todos.push(todo.clone());
            Ok(todo)
        }),
    }
    .service()
}
# let service = service();
# let ask = |request: Request| uxide::headless::wait_for(service.answer(request));
# assert_eq!(ask(add_todo("Buy bread".into()).into()).status, 401);
# let answer = ask(add_todo("Buy bread".into()).header("Authorization", "Bearer ada's token").into());
# assert_eq!((answer.status, answer.text().as_str()), (200, r#"{"id":1,"title":"Buy bread (Ada)"}"#));
# assert_eq!(ask(Request::get("/todos/1")).status, 200);
# assert_eq!(ask(Request::get("/todos/8")).status, 404);
```

`Handlers` comes from `#[endpoints]` and has a field for each description. Without `todo` the server does not compile, and the error names it: ``missing field `todo` in initializer of `Handlers` ``. Since the next version. `Service::new().on(todo::serve_in(…))` adds endpoints one by one, for a server that answers only a part. **It says nothing about one that you forget**: the app gets a 404 then, so test every endpoint with [`answer_from`](testing.md).

The handler gets what the layer passes on, then the arguments with their types, and must return the type of the description.

- `Layer::new()` passes nothing on: then the handler starts with `()`, as in `async |(), id| …`. `Layer::with(value)` passes on a copy of the value.
- **A step** stands before the handlers. `next.run(…)` goes on, with a value for the ones after it; without it, the step answers itself. It sees the answer too, for a log:

    ```rust
    # use uxide::{Layer, Next, Request, Response};
    async fn log<C>(context: C, request: &Request, next: Next<C>) -> Response {
        let response = next.run(context).await;
        println!("{} {}: {}", request.method, request.url, response.status);
        response
    }
    let public = Layer::new().step(log);
    ```

- A handler that wants a `Session` does not compile with a layer that has none. So nobody can forget the check.
- Who may not ask gets the refusal of the step, before the server has looked at the arguments. After the steps, a request that does not fit is answered with 400.
- The endpoints for signing in and out are yours to write: [Sessions](sessions.md) has them in full.

`serve` and `serve_with` from before 0.4 still work, with a warning, since they do not say who may call the endpoint.

## Errors

The message of a `Refusal` is the error in the app, so write it for the person who uses the app:

```rust
# use uxide::Refusal;
# struct Database;
# impl Database { async fn load(&self, id: u32) -> Result<Option<String>, std::fmt::Error> { if id == 0 { Err(std::fmt::Error) } else { Ok(None) } } }
async fn load(database: &Database, id: u32) -> Result<String, Refusal> {
    // Any error with `?`: the app hears "Something went wrong on the server",
    // and the reason goes to the log of the server.
    let found = database.load(id).await?;
    found.ok_or(Refusal::new(404, "This todo is gone"))
}
# let of = |id| uxide::headless::wait_for(load(&Database, id)).unwrap_err();
# assert_eq!((of(0).status, of(1).status), (500, 404));
```

The log is the standard error output, or what you give to `on_server_error(|message| …)`. A handler that panics is answered in the same way.

If the app has to do something about an error, give the description a type for it:

```rust
use serde::{Deserialize, Serialize};
use uxide::prelude::*;

#[derive(Serialize, Deserialize)]
pub enum TodoError {
    TitleTaken,
    TooLong { most: usize },
}

#[endpoint(POST, "/todos")]
pub fn add_todo(title: String) -> Result<u32, TodoError>;

// The server: `Ok(Err(…))` is an answer of this endpoint, `Err(…)` still a `Refusal`.
let service = Service::new().on(add_todo::serve_in(&Layer::new(), async |(), title| {
    if title.len() > 80 {
        return Ok(Err(TodoError::TooLong { most: 80 }));
    }
    Ok(Ok(1))
}));

// The app:
async fn add(title: Signal<String>) {
    match add_todo(title.get()).await {
        Ok(_) => title.set(String::new()),
        Err(Failed::Refused(TodoError::TitleTaken)) => alert("Not added", "There is one with this title"),
        Err(Failed::Refused(TodoError::TooLong { most })) => alert("Not added", &format!("At most {most} letters")),
        Err(Failed::Other(message)) => alert("Not added", &message), // no connection, a `Refusal`
    }
}
# #[component]
# fn App() -> impl IntoView {
#     let title = signal("x".repeat(90));
#     ux! { Button { on_click: async move || add(title).await, "Add" } }
# }
# let app = uxide::headless::Headless::mount(App);
# app.click("Add");
# app.answer_from(&service);
# assert_eq!(app.dialogs(), ["Not added: At most 80 letters"]);
```

A query keeps only a text: the one of the error if it implements `Display`, or else "The server refused this".

## Apps that are not updated

People keep an app for months, and the server has to understand all of them. The tests of Uxide check these rules:

| A change of the description | Apps from before it |
|---|---|
| A new argument that is an `Option` | work: the server gets `None` |
| A new argument of another type | **break**: 400 |
| An argument less | work: the server ignores what they send |
| A new field in an answer | work: they ignore it |
| A field less in an answer, or with another type | **break**, unless it is an `Option` in the app or has `#[serde(default)]` |
| A new variant in the error | work: they get `Failed::Other` with its text, so give the error a `Display` |
| A new variant in an answer | **break** when they get it, unless the enum has a variant with `#[serde(other)]` |
| Another name, address or method | **break** |

For a change that breaks them, add an endpoint with a new name and address, and keep the old one until the old apps are gone. [`update_required`](after-release.md) can ask people for a newer version.

## Limits

These hold without a word from you. Each has a function on `Service` that changes it:

| | | |
|---|---|---|
| The body of a request | 1 MB, or 413 | `max_body(bytes)` |
| The time for an answer | 30 seconds, or 503 | `time_limit(time)` |
| Open [streams](#streams) with the same `Authorization`, and of all | 20 and 10,000, or 429 and 503 | `max_streams(20, 10_000)` |
| How long a stream lasts until it has to pass the steps again | 5 minutes | `stream_time(time)` |

For one endpoint: `add_photo::serve_in(…).max_body(10 << 20)`, and `.time_limit(…)`. When the time is over, the work is dropped where it waits. Code that computes without an `.await` cannot be stopped, so it belongs on a thread of its own.

A stream without the header `Authorization` counts only among all of them. If everybody may open one, let what stands before your server limit the connections of one address.

**Nothing but a `GET` is sent twice by Uxide**, also with `retries`. When the connection is lost during a `POST`, the app gets an error, although the server may have done its work. Where doing it twice would be bad, such as a payment, make up a number for it in the app, send it along, and let the server do each number once: people press a button again, and Chrome and Firefox send a request again by themselves when a connection of HTTP/1.1 breaks.

## Groups

`merge` adds the endpoints of another `Service`, with their layers and limits. So each part of a large server can have a file with a `service()` of its own:

```rust,ignore (parts of a larger project)
Service::new().merge(todos::service(&signed_in)).merge(friends::service(&signed_in)).merge(admin::service(&admins))
```

`nest("/v1", service)` also puts something in front of the addresses. The description does not know about it, so it is for an app whose `http::set_base_url` ends in `/v1`.

Two handlers for the same address end the server at its start, with a message. `/todos/new` goes before `/todos/{id}`, whichever was added first.

## Streams

An endpoint with `STREAM` sends one answer after the other, for as long as the app listens:

```rust
use serde::{Deserialize, Serialize};
use uxide::prelude::*;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Todo { pub id: u32, pub title: String }

#[endpoint(GET, "/todos")]
pub fn todos() -> Vec<Todo>;

#[endpoint(STREAM, "/todos/new")]
pub fn new_todos() -> Todo;

// The server. A `Topic` lives as long as the server; `topic.send(todo)` from anywhere.
let topic = Topic::new();
let public = Layer::with(topic.clone());
let service = Service::new()
    .on(new_todos::serve_in(&public, async |topic: Topic<Todo>| Ok(topic.feed())))
#     .on(todos::serve_in(&public, async |_| Ok(vec![Todo { id: 1, title: "Buy bread".into() }])))
    // … and the others
    ;

// The app: for as long as the component is shown.
#[component]
fn Todos() -> impl IntoView {
    let all = query_endpoint(todos);
    let newest = signal(String::new());
    stream_endpoint(new_todos, move |todo| {
        newest.set(todo.title);
        invalidate("/todos");
    })
    .on_start(|| invalidate("/todos"));
    ux! {
        View {
            Text { "New: {newest}" }
            if let Load::Ready(all) = all.get() { for todo in all { Text { text: todo.title } } }
        }
    }
}
# let app = uxide::headless::Headless::mount(Todos);
# app.answer_from(&service);
# topic.send(Todo { id: 2, title: "Call Ada".into() });
# app.answer_from(&service);
# assert_eq!(app.texts(), ["New: Call Ada", "Buy bread"]);
```

- **Nothing gets lost.** After a lost connection the app says which message it saw last, and the `Topic` sends the ones after it. It keeps the last 256 (`Topic::keeping(5_000)` for more), in memory.
- **`on_start` runs when the messages begin anew**: the first time, and when the app was away for too long or the server was started again. Load there what the messages are about.
- `topic.feed_of(move |todo| todo.owner == session.user)` sends only what this person may see. The others stay on the server.
- A lost connection is made again: after about 1, 2, 4… and at most 30 seconds, and at once when the user comes back to the app. `is_open()` says whether there is one now.
- When the server refuses, as with 401, the app does not try again by itself. `error()` is the message, and `reopen()` tries again, for example after signing in.
- The stream passes the steps of its layer again every 5 minutes. So a session that has ended does not listen for longer than that.
- It is plain HTTP (`text/event-stream`), with the headers of `http::set_header`. For messages in both directions use a [WebSocket](network.md).
- With HTTP/1.1 a browser opens only six connections to a server at once, and each stream is one of them. Let what stands before your server speak HTTP/2.
- A topic is in the memory of one process. With several, tell each about a new message, for example with `LISTEN` of PostgreSQL. An app that comes to another one starts anew.

## On the network

With the feature `server` of `uxide`, one line starts it:

```toml
[dependencies]
uxide = "0.4"

# For the server only. `uxide_desktop` stands for desktop apps, which a server cannot be a part of.
[target.'cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_desktop)))'.dependencies]
uxide = { version = "0.4", features = ["server"] }
```

```rust,ignore (needs the feature server, and runs until it is stopped)
// main.rs
fn main() -> std::io::Result<()> {
    uxide::server::run_blocking(my_app::server::service(), "127.0.0.1:8080")
}
```

### Run both

`uxide run ios`, or any other platform, also builds and starts the server, and ends it with the app. Since the next version; before, start it with `cargo run` in another terminal.

```text
$ uxide run android --hot
Building the server…
server | Listening on http://127.0.0.1:8080
Building…
```

- **Which program:** the one of the app's own package, if its `uxide` has the feature `server`. For a package of its own write `server = "my-server"` under [`[run]`](../reference/config.md#run). `server = false` there, or `--no-server`, leaves it to you.
- **The address:** put the one of the server into `[run.env]` and read it with [`env`](../reference/commands.md#values-for-development). `http://127.0.0.1:8080` works in simulators, on Android emulators and phones on a cable, in browsers and in desktop apps. When another program has the port, the server takes the next free one, and the app is told.
- **With `--watch` and `--hot`** the server starts again when its own code has changed. A change of a screen leaves it alone, with everything it holds in memory.
- **With `uxide run web --phone`** everybody in your network can reach the server too, as they can the app.
- A server made with something else than `uxide::server` works as well, if it prints its address or listens where `[run.env]` says. It does not move to another port by itself.

In an `async fn main` with tokio, for example to connect to a database first, write `uxide::server::run(service, "127.0.0.1:8080").await`.

- **Put something before it that speaks HTTPS**, such as Caddy or nginx. The server speaks HTTP/1.1 without encryption. With nginx, streams need `proxy_buffering off;`.
- A release build of the app sends nothing to an `http://` address in `set_base_url`, only to `https://`: anybody in the same Wi-Fi could read along. For a server in a network of your own there is `http::allow_unencrypted()`.
- For a web app at another address than the server, `service.allow_origin("https://app.example.com")` answers what browsers ask before a request (CORS).
- A connection that says nothing for 30 seconds is closed, and a body that is too large is not read to its end.
- With Ctrl+C, or when the system tells it to end, the server takes no new requests and gives the open ones ten seconds. Streams end at once, and the apps open them again.
- The feature is built on `hyper` and `tokio`, and on nothing else. Without it, `uxide` has neither.

### In a web framework

A `Service` knows no web framework. It takes a `Request` and gives a `Response`, so it also fits into the one you have. With axum:

```rust,ignore (needs the crates axum and futures-util)
use axum::{Router, body::{Body, to_bytes}, extract::State, response::IntoResponse};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use futures_util::stream::unfold;
use uxide::{Refusal, Reply, Request, Service};

async fn api(State(service): State<Service>, asked: axum::extract::Request) -> impl IntoResponse {
    let (parts, body) = asked.into_parts();
    let mut request = Request::new(parts.method.as_str(), parts.uri.to_string());
    for (name, value) in &parts.headers {
        request = request.header(name.as_str(), value.to_str().unwrap_or_default());
    }
    // Not more than the service would take.
    let limit = service.body_limit(&request.method, &request.url);
    let Reply { response, stream } = match to_bytes(body, limit).await {
        Ok(body) => {
            request.body = Some(body.to_vec());
            service.reply(request).await
        }
        Err(_) => Reply { response: Refusal::new(413, "This is too large").into(), stream: None },
    };
    let mut headers = HeaderMap::new();
    for (name, value) in &response.headers {
        if let (Ok(name), Ok(value)) = (name.parse::<HeaderName>(), HeaderValue::from_str(value)) {
            headers.append(name, value);
        }
    }
    let body = match stream {
        // Each part goes out as it comes. When the app is gone, axum drops the stream.
        Some(stream) => Body::from_stream(unfold(stream, async |mut stream| {
            Some((Ok::<_, std::io::Error>(stream.next().await?), stream))
        })),
        None => Body::from(response.body),
    };
    (StatusCode::from_u16(response.status).unwrap(), headers, body)
}

fn router(service: Service) -> Router {
    Router::new().fallback(api).with_state(service)
}
```

Without streams, `service.answer(request).await` gives the `Response` alone, and `futures-util` is not needed.

## Testing both together

`answer_from` lets the service answer all waiting requests of the app, without a network. It connects its streams too, and hands over what was sent until then:

```rust
use uxide::headless::Headless;
use uxide::prelude::*;

#[endpoint(POST, "/todos")]
fn add_todo(title: String) -> u32;

#[component]
fn App() -> impl IntoView {
    ux! {
        Button {
            on_click: async || if let Err(error) = add_todo(String::new()).await { alert("Not added", &error) },
            "Add"
        }
    }
}

let service = Service::new().on(add_todo::serve_in(&Layer::new(), async |(), title: String| {
    if title.is_empty() { Err(Refusal::new(400, "A todo needs a title")) } else { Ok(1) }
}));
let app = Headless::mount(App);
app.click("Add");
app.answer_from(&service);
assert_eq!(app.dialogs(), ["Not added: A todo needs a title"]);
```

`stream_lose(url)` cuts a stream, and after `advance(1_000)` the next `answer_from` connects it again.

## Where the code goes

The example [`todos`](https://github.com/k18k/uxide/tree/main/examples/todos) is one crate: `src/lib.rs` is the app, `src/main.rs` is the server, which `uxide run` starts with it. `uxide new my-app --template server` starts with the same parts. Since 0.2. Crates that only the server needs, such as one for a database, go under a `target` in `Cargo.toml`, so that they stay out of the app:

```toml
[target.'cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_desktop)))'.dependencies]
sqlx = { version = "0.8", features = ["postgres", "runtime-tokio"] }
```

In a larger project make three crates of it: the description, the app and the server.

The server depends on `uxide` for the description. On a server only its part for tests is compiled, without views of any platform.
