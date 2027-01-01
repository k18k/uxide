# The RPC server: one async fn for app and server

This page shows the server that Uxide has built in. A procedure is one `async fn` with its body, its name is its address, and the app calls it. If you know tRPC, you know most of it. Since 0.7, in place of the endpoints from before.

If your app has a server of its own in Rust, this is the way to write it: there is no other framework to choose, and no request to write by hand. A renamed field stops the app from compiling until it knows the new name.

- [Procedures](#procedures) say what the server can do, and [contexts](#contexts) who may ask.
- [The router](#the-router) names them all in one place, and [the app](#the-app) calls them like functions.
- [On the network](#on-the-network) puts the server there: `uxide::server::run_blocking(api::router(App::connect()?), "127.0.0.1:8080")`.
- `uxide new my-app --template server` makes a project with all of it.

## Procedures

The first argument is the context, the others are the input:

```rust
# mod api {
#     use uxide::rpc;
#     pub mod todos {
// api/todos.rs
use uxv::Uxv;
use uxide::rpc;

#[rpc::server]
use super::context::{App, Session};

#[derive(Clone, PartialEq, Uxv)]
pub struct Todo { pub id: u32, pub owner: String, pub title: String, pub done: bool }

#[derive(Uxv, rpc::Error)]
pub enum AddError { Empty, TooLong { most: usize } }

#[rpc::query]
pub async fn list(app: App, open_only: bool) -> rpc::Result<Vec<Todo>> {
    Ok(app.db.todos(open_only).await?)
}

#[rpc::mutation]
pub async fn add(session: Session, title: String) -> rpc::Result<Todo, AddError> {
    if title.trim().is_empty() {
        return Err(AddError::Empty.into());
    }
    let todo = session.db.insert(&session.user, title).await?;
    session.todos.send(todo.clone());
    Ok(todo)
}

#[rpc::subscription]
pub async fn added(session: Session) -> rpc::Result<rpc::Feed<Todo>> {
    Ok(session.todos.feed_of(move |todo| todo.owner == session.user.id))
}
#     }
#     #[rpc::server]
#     pub mod context {
#         use uxide::rpc;
#         use super::todos::Todo;
#         #[derive(Clone)]
#         pub struct User { pub id: String }
#         #[derive(Clone)]
#         pub struct Db;
#         impl Db {
#             pub async fn todos(&self, _: bool) -> std::io::Result<Vec<Todo>> { Ok(vec![]) }
#             pub async fn insert(&self, user: &User, title: String) -> std::io::Result<Todo> {
#                 Ok(Todo { id: 1, owner: user.id.clone(), title, done: false })
#             }
#             pub async fn user_by_token(&self, token: &str) -> std::io::Result<Option<User>> {
#                 Ok((token == "good").then(|| User { id: "ada".into() }))
#             }
#         }
#         #[rpc::root]
#         #[derive(Clone)]
#         pub struct App { pub db: Db, pub todos: rpc::Topic<Todo> }
#         pub struct Session { pub db: Db, pub todos: rpc::Topic<Todo>, pub user: User }
#         #[rpc::middleware]
#         async fn session(app: App, request: &rpc::Request) -> rpc::Result<Session> {
#             let token = request.bearer().ok_or(rpc::Refusal::new(401, "Sign in first"))?;
#             let user = app.db.user_by_token(token).await?.ok_or(rpc::Refusal::new(401, "Sign in again"))?;
#             Ok(Session { db: app.db, todos: app.todos, user })
#         }
#     }
#     rpc::router! { todos: { list, add, added } }
# }
# use api::context::{App, Db};
# let server = api::router(App { db: Db, todos: uxide::rpc::Topic::new() });
# let ask = |call: uxide::rpc::Call<api::todos::add>| uxide::headless::wait_for(server.answer(call.into()));
# assert_eq!(ask(api::todos::add("Buy bread".into())).status, 401);
# assert_eq!(ask(api::todos::add("Buy bread".into()).header("Authorization", "Bearer good")).status, 200);
# assert_eq!(ask(api::todos::add("".into()).header("Authorization", "Bearer good")).status, 422);
```

| | For | |
|---|---|---|
| `#[rpc::query]` | reading | Is asked again after a failure, if `retries` says so |
| `#[rpc::mutation]` | changing something | Uxide never sends it twice |
| `#[rpc::subscription]` | one message after the other | Returns an `rpc::Feed`, see [Subscriptions](#subscriptions) |

**An app contains nothing of the bodies.** When the app is built for any target, the macro leaves only the call: the same name and arguments, without the context. The target decides that, not a feature that somebody could forget. In a `cargo test` both sides are there.

What else is only for the server gets `#[rpc::server]`: an import, a function or a whole module. Without it the build of the app says that it does not find the name. A context needs no import if you write its path, `app: super::context::App`, since that argument is left out as well.

> `#[rpc::server] mod context;`, for a module in a file of its own, needs Rust 1.99. With an older one write a plain `mod context;`, and `#[rpc::server]` at the imports in that file.

## Contexts

The type of the first argument says who may call, and what the procedure gets. Contexts are code of the server:

```rust
# mod api {
#     use uxide::rpc;
#     pub mod context {
// api/context.rs
use uxide::rpc;
# #[derive(Clone)]
# pub struct User;
# #[derive(Clone)]
# pub struct Db;
# impl Db { pub async fn user_by_token(&self, token: &str) -> std::io::Result<Option<User>> { Ok((token == "good").then_some(User)) } }

/// Every request begins with this.
#[rpc::root]
#[derive(Clone)]
pub struct App { pub db: Db }

pub struct Session { pub db: Db, pub user: User }

#[rpc::middleware]
async fn session(app: App, request: &rpc::Request) -> rpc::Result<Session> {
    let token = request.bearer().ok_or(rpc::Refusal::new(401, "Sign in first"))?;
    let user = app.db.user_by_token(token).await?.ok_or(rpc::Refusal::new(401, "Sign in again"))?;
    Ok(Session { db: app.db, user })
}
#     }
#     use context::Session;
#     #[rpc::query]
#     pub async fn me(session: Session) -> rpc::Result<bool> { Ok(true) }
#     rpc::router! { me }
# }
# let server = api::router(api::context::App { db: api::context::Db });
# let ask = |token: &str| uxide::headless::wait_for(server.answer(api::me().header("Authorization", token).into())).status;
# assert_eq!((ask("Bearer good"), ask("Bearer bad")), (200, 401));
```

- **A procedure that takes `Session` passes through `session` by itself.** Nobody can forget the check, and nobody adds it to a list.
- One type comes from exactly one middleware. Two for the same type do not compile, and neither does a procedure whose context nobody makes.
- A middleware can begin with the context of another one: `async fn admin(session: Session) -> rpc::Result<Admin>`. It takes the `request` only if it needs it.
- Who may not ask gets the refusal before the server has looked at the input.
- Uxide has no session system. [Sessions](sessions.md) writes one out in full.

A middleware that wants to see the answer too, as for a log, takes `next` and goes on by itself:

```rust
# mod api {
use uxide::rpc;

/// What the server begins with. No procedure takes it, so every call passes through `log`.
#[rpc::root]
#[derive(Clone)]
pub struct Start;

pub struct App;

#[rpc::middleware]
async fn log(_: Start, request: &rpc::Request, next: rpc::Next<App>) -> rpc::Response {
    let response = next.run(App).await;
    println!("{}: {}", request.url, response.status);
    response
}
# #[rpc::query]
# pub async fn hello(app: App) -> rpc::Result<u32> { Ok(1) }
# rpc::router! { hello }
# }
# assert_eq!(uxide::headless::wait_for(api::router(api::Start).answer(api::hello().into())).status, 200);
```

## The router

There is one router, at the top, and app and server share it:

```rust,ignore (the files of a larger project)
// api.rs
use uxide::rpc;

pub mod account;
pub mod todos;

#[rpc::server]
pub mod context;

rpc::router! {
    todos: { list, add, set_done, added },
    account: {
        sign_in,
        sign_out,
        me,
        sessions: { list, revoke },
    },
}
```

- A router holds procedures and routers, as deep as you want. The routers are your modules: `account: { sessions: { list } }` is the function `api::account::sessions::list`.
- The way to a procedure is its address, so two of them may have the same name: `todos.list` and `account.sessions.list`.
- **A procedure that is not here cannot be called**: the call does not compile. So no app asks for something that the server does not have.
- It makes the function `api::router(app)` for the server, which takes the context with `#[rpc::root]`.

On the network every call is a `POST` to the full name, such as `POST /rpc/account.sessions.list`, with the input as JSON. There are no methods and no addresses to choose. Anything else is refused with 405, also a `GET /` with which a load balancer looks whether the server is alive: let it open a connection instead.

## The app

```rust
# mod api {
#     use uxide::rpc;
#     pub mod todos {
#         use uxv::Uxv;
#         use uxide::rpc;
#         #[rpc::server]
#         use super::context::{App, Session};
#         #[derive(Clone, PartialEq, Uxv)]
#         pub struct Todo { pub id: u32, pub owner: String, pub title: String }
#         #[derive(Uxv, rpc::Error)]
#         pub enum AddError { Empty, TooLong { most: usize } }
#         #[rpc::query]
#         pub async fn list(app: App) -> rpc::Result<Vec<Todo>> { Ok(app.all.lock().unwrap().clone()) }
#         #[rpc::mutation]
#         pub async fn add(session: Session, title: String) -> rpc::Result<Todo, AddError> {
#             if title.is_empty() { return Err(AddError::Empty.into()); }
#             let todo = Todo { id: 1, owner: session.user, title };
#             session.app.all.lock().unwrap().push(todo.clone());
#             session.app.todos.send(todo.clone());
#             Ok(todo)
#         }
#         #[rpc::subscription]
#         pub async fn added(session: Session) -> rpc::Result<rpc::Feed<Todo>> {
#             Ok(session.app.todos.feed_of(move |todo| todo.owner == session.user))
#         }
#     }
#     #[rpc::server]
#     pub mod context {
#         use std::sync::{Arc, Mutex};
#         use uxide::rpc;
#         use super::todos::Todo;
#         #[rpc::root]
#         #[derive(Clone, Default)]
#         pub struct App { pub all: Arc<Mutex<Vec<Todo>>>, pub todos: rpc::Topic<Todo> }
#         pub struct Session { pub app: App, pub user: String }
#         #[rpc::middleware]
#         async fn session(app: App, request: &rpc::Request) -> rpc::Result<Session> {
#             let user = request.bearer().ok_or(rpc::Refusal::new(401, "Sign in first"))?;
#             Ok(Session { user: user.to_string(), app })
#         }
#     }
#     rpc::router! { todos: { list, add, added } }
# }
use api::todos::AddError;
use uxide::prelude::*;
use uxide::rpc::{self, mutation, query, subscription};

#[component]
fn Todos() -> impl IntoView {
    let title = signal(String::new());

    let all = query(api::todos::list);
    let add = mutation(api::todos::add);

    subscription(api::todos::added, |_| invalidate(api::todos::list));

    ux! {
        View {
            TextInput { value: title, placeholder: "What is there to do?" }
            Button {
                disabled: add.is_running(),
                on_click: move || add.run(title.get()).then(|result| match result {
                    Ok(_) => invalidate(api::todos::list),
                    Err(rpc::Failed::Refused(AddError::Empty)) => alert("Not added", "Give it a title"),
                    Err(other) => alert("Not added", &other),
                }),
                "Add"
            }
            if let Load::Ready(all) = all.get() {
                for todo in all { Text { text: todo.title } }
            }
        }
    }
}
# let app = uxide::headless::Headless::mount(Todos);
# let server = api::router(Default::default());
# http::set_header("Authorization", Some("Bearer ada"));
# app.click("Add");
# app.answer_from(&server);
# assert_eq!(app.dialogs(), ["Not added: Give it a title"]);
# app.type_text("What is there to do?", "Buy bread");
# app.click("Add");
# app.answer_from(&server);
# assert_eq!(app.texts(), ["Buy bread"]);
```

Set the address of the server once at the start, with `http::set_base_url("https://api.example.com")`.

| | |
|---|---|
| `query(api::todos::list)` | Loads and keeps the answer. With arguments give it a closure, `query(move \|\| api::todos::list(open_only.get()))`: it loads again when a signal in it changes. `query_options(options, …)` takes [options](data.md#options) |
| `mutation(api::todos::add)` | Sends one change at a time. `run` takes one argument as it is, several as a tuple `run((id, done))`, and none as `run(())`. `is_running()` is a signal, `error()` says why the last one failed |
| `subscription(api::todos::added, \|todo\| …)` | Listens for as long as the component is shown |
| `invalidate(api::todos::list)` | Loads the answers again, whatever their input was |
| `api::todos::add(title).await` | Calls it once, in async code. `.send(\|result\| …)` works without async |
| `rpc::OutputOf<api::todos::add>`, `rpc::ErrorOf<…>` | The types |

- **Import `query` and `mutation` from `uxide::rpc`.** Those of the prelude, `query("posts", || Request::get("/posts"))`, are for [servers that are not yours](data.md). When a file needs both, write `rpc::query(…)`.
- To show a change before the server confirms it: `set_query_data(&api::todos::list().key(), value)`.

## Errors

There is one `Result`, and `?` works on everything:

| In a procedure | The app gets |
|---|---|
| `?` on any `std::error::Error` | "Something went wrong on the server", with status 500. The reason stays in the log of the server |
| `rpc::Refusal::new(404, "This todo is gone")` | This message and status, so write it for the person who uses the app |
| The procedure's own error, `AddError::Empty.into()` | `Failed::Refused(AddError::Empty)`, to match on |
| Nothing: the input breaks a [rule](#the-input-is-checked) | `Failed::Invalid(errors)`, and the procedure did not run |

- The log is the standard error output, or what you give to `rpc::on_server_error(|message| …)`. A procedure that panics is answered like one with an error.
- An error of your own has `#[derive(Uxv, rpc::Error)]`. It must not implement `std::error::Error`, because then `?` would have two ways to turn it into an answer.
- Give it a `Display` if there will be more variants later: an app that does not know one shows this text. Without it the text is "The server refused this". A query keeps only a text too.
- A function that several procedures call returns `Result<T, rpc::Refusal>`. Then `?` works in all of them.

## The input is checked

What an app sends may come from anybody. The types of a procedure take `#[derive(Uxv)]` of [uxv](https://docs.rs/uxv), and the rules stand in them, once for the app and the server:

```rust
use uxv::{Place, Uxv};

#[derive(Uxv)]
struct Order {
    #[uxv(email)]
    email: String,
    #[uxv(min = 1, max = 50)]
    lines: Vec<Line>,
}

#[derive(Uxv)]
#[uxv(in = Order)]
struct Line {
    #[uxv(rule = is_new)]
    product: u32,
    #[uxv(min = 1)]
    count: u32,
}

/// A rule of your own can read all of the order, and knows where it is.
fn is_new(product: &u32, order: &Order, place: &Place) -> bool {
    !order.lines[..place.index()].iter().any(|line| line.product == *product)
}

let text = r#"{ "email": "ada", "lines": [{ "product": 1, "count": 0 }] }"#;
let errors = Order::from_json(text).err().unwrap();
assert_eq!(errors.to_string(), "lines[0].count is less than 1, email is not of the form email");
```

A procedure with `order: Order` runs only for an order that is right, so it checks nothing of this again. If not, the app gets all mistakes at once, each with the way to it: `order.lines[0].count`. The same struct makes a [form](forms.md).

- **What nobody knows is refused**, such as a misspelled field. `#[uxv(loose)]` at a struct ignores it.
- **An app reads answers as they come**: it ignores new fields and runs no rules, so that a newer server does not break it.

### Rules that ask the server

Whether a product is in stock only the server knows. Such a rule is a function with `#[rpc::server]`, and stands at the field like the others:

```rust
mod api {
    use uxide::rpc;
    use uxv::Uxv;

    #[derive(Uxv)]
    pub struct Order {
        pub lines: Vec<Line>,
    }

    #[derive(Uxv)]
    #[uxv(in = Order)]
    pub struct Line {
        pub product: usize,
        #[uxv(min = 1, server = is_in_stock(product))]
        pub count: u32,
    }

    #[rpc::server]
    async fn is_in_stock(count: &u32, product: &usize, app: &App) -> Result<(), String> {
        let left = app.stock.get(*product).copied().unwrap_or(0);
        if *count <= left { Ok(()) } else { Err(format!("Only {left} are left")) }
    }

    #[rpc::root]
    #[derive(Clone)]
    pub struct App {
        pub stock: Vec<u32>,
    }

    #[rpc::mutation]
    pub async fn buy(_app: App, order: Order) -> rpc::Result<usize> {
        Ok(order.lines.len()) // everything is in stock
    }

    rpc::router! { buy }
}
# use api::*;
# let server = router(App { stock: vec![5] });
# let order = Order { lines: vec![Line { product: 0, count: 9 }] };
# let answer = uxide::headless::wait_for(server.answer(buy(order).into()));
# assert!(answer.text().contains("order.lines[0].count: Only 5 are left"), "{}", answer.text());
```

- **It takes what it needs**, in this order: the value, the fields that it names, the whole such as `&Order`, `&uxv::Place`, and always a context at the end. That is the one with `#[rpc::root]`, or the context of the procedure, such as `&Session`.
- **A procedure that lacks the context does not compile**: "a rule of the server needs `&Session`, and this procedure has only `App`".
- **Nothing of it is in the app.** Import it without `#[rpc::server]` if it is in another module: the app knows its name.
- **It answers** with `bool`, or with `Result<(), E>`. `E` is a text for the user, your own error with `#[derive(Uxv, rpc::Error)]`, whose name becomes the code of the mistake, or a `uxv::Issue`. With an `rpc::Result<bool>`, `?` works for a database that fails: the app then hears that something went wrong, and nothing about the input.
- **It runs by itself** before the procedure, after all other rules and only if they have found nothing. All answers come at once.
- **One after another, and at most 1000 for one input.** For more write `#[rpc::mutation(max_rules = 5000)]`. For a long list, one rule at the list that asks the database once is faster than one at each item.
- Between the rule and the procedure somebody else can buy the last one. What must not happen twice is still for the transaction in the procedure.

## Apps that are not updated

People keep an app for months, and the server has to understand all of them. The tests of Uxide check these rules:

| A change of a procedure | Apps from before it |
|---|---|
| A new argument that is an `Option` | work: the server gets `None` |
| A new argument of another type | **break**: 422 |
| An argument less | work: the server ignores what they send |
| A field less in a struct that the server takes | **break**: 422, unless the struct has `#[uxv(loose)]` |
| A stricter rule for what the server takes | work, and get its error for what breaks it |
| A new field in an answer, or a new rule for it | work: an app shows what the server says |
| A field less in an answer, or with another type | **break**, unless it is an `Option` in the app or has `#[uxv(default)]` |
| A new variant in the error | work: they get `Failed::Other` with its text |
| A new variant in an answer | **break** when they get it, unless the enum has a variant with `#[uxv(other)]` |
| Another name, or another place in the router | **break**: 404 |

For a change that breaks them, add a procedure with a new name, and keep the old one until the old apps are gone. [`update_required`](after-release.md) can ask people for a newer version.

## Limits

These hold without a word from you. Each has a function that changes it, `api::router(app).max_body(bytes)`:

| | | |
|---|---|---|
| The body of a request | 1 MB, or 413 | `max_body(bytes)` |
| The time for an answer | 30 seconds, or 503 | `time_limit(time)` |
| Open [subscriptions](#subscriptions) with the same `Authorization`, and of all | 20 and 10,000, or 429 and 503 | `max_streams(20, 10_000)` |
| How long one lasts until it has to pass the middlewares again | 5 minutes | `stream_time(time)` |

For one procedure: `#[rpc::mutation(max_body = 10 << 20, time_limit = std::time::Duration::from_secs(60))]`. When the time is over, the work is dropped where it waits. Code that computes without an `.await` cannot be stopped, so it belongs on a thread of its own.

A subscription without the header `Authorization` counts only among all of them. If everybody may open one, let what stands before your server limit the connections of one address.

**Uxide never sends a mutation twice.** When the connection is lost meanwhile, the app gets an error, although the server may have done its work. Where doing it twice would be bad, such as a payment, make up a number for it in the app, send it along, and let the server do each number once: people press a button again.

A body has to be `application/json`, or the answer is 415. A page of somebody else can make a browser send a form or plain text with the cookies of your user, but not JSON.

## Subscriptions

They work on every platform, in browsers too. In the server a `Topic` sends the messages, and lives as long as the server:

```rust
# mod api {
use uxide::rpc;

#[rpc::root]
#[derive(Clone)]
pub struct App { pub lines: rpc::Topic<String> }

#[rpc::subscription]
pub async fn new_lines(app: App) -> rpc::Result<rpc::Feed<String>> {
    Ok(app.lines.feed())
}

#[rpc::mutation]
pub async fn write(app: App, line: String) -> rpc::Result<()> {
    app.lines.send(line); // from anywhere, also from a thread of its own
    Ok(())
}
# rpc::router! { new_lines, write }
# }
# use uxide::prelude::*;
# use uxide::rpc::{Topic, subscription};

#[component]
fn Lines() -> impl IntoView {
    let newest = signal(String::new());
    let lines = subscription(api::new_lines, move |line| newest.set(line)).on_start(|| { /* load what is there */ });
    ux! {
        View {
            Text { "New: {newest}" }
            if !lines.is_open() { Text { "No connection" } }
        }
    }
}
# let app = uxide::headless::Headless::mount(Lines);
# let server = api::router(api::App { lines: Topic::new() });
# app.answer_from(&server);
# uxide::headless::wait_for(server.answer(api::write("Hello".into()).into()));
# app.answer_from(&server);
# assert_eq!(app.texts(), ["New: Hello"]);
```

- **Nothing gets lost.** After a lost connection the app says which message it saw last, and the `Topic` sends the ones after it. It keeps the last 256 (`Topic::keeping(5_000)` for more), in memory.
- **`on_start` runs when the messages begin anew**: the first time, and when the app was away for too long or the server was started again. Load there what the messages are about: `.on_start(|| invalidate(api::todos::list))`.
- `topic.feed_of(move |todo| todo.owner == session.user.id)` sends only what this person may see. The others stay on the server.
- A lost connection is made again: after about 1, 2, 4… and at most 30 seconds, and at once when the user comes back to the app. `is_open()` says whether there is one now.
- When the server refuses, as with 401, the app does not try again by itself. `error()` is the message, and `reopen()` tries again, for example after signing in.
- It passes its middlewares again every 5 minutes. So a session that has ended does not listen for longer than that.
- It is the answer to a `POST`, as every call, that goes on (`text/event-stream`), with the headers of `http::set_header`. For messages in both directions use a [WebSocket](network.md).
- With HTTP/1.1 a browser opens only six connections to a server at once, and each subscription is one of them. Let what stands before your server speak HTTP/2.
- A topic is in the memory of one process. With several, tell each about a new message, for example with `LISTEN` of PostgreSQL. An app that comes to another one starts anew.

## On the network

With the feature `server` of `uxide`, one line starts it:

```toml
[dependencies]
uxide = "0.8"

# For the server only. The last two names stand for apps with GTK and WinUI, which a server cannot be a part of.
[target.'cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows)))'.dependencies]
uxide = { version = "0.8", features = ["server"] }
```

```rust,ignore (needs the feature server, and runs until it is stopped)
// main.rs
use my_app::api::{self, context::App};

fn main() -> std::io::Result<()> {
    uxide::server::run_blocking(api::router(App::connect()?), "127.0.0.1:8080")
}
```

### Run both

`uxide run ios`, or any other platform, also builds and starts the server, and ends it with the app. Since 0.6; before, start it with `cargo run` in another terminal.

```text
$ uxide run android --hot
Building the server…
server | Listening on http://127.0.0.1:8080
Building…
```

- **Which program:** the one of the app's own package, if its `uxide` has the feature `server`. For a package of its own write `server = "my-server"` under [`[run]`](../reference/config.md#run). `server = false` there, or `--no-server`, leaves it to you.
- **The address:** put the one of the server into `[run.env]` and read it with [`env`](../reference/commands.md#values-for-development). `http://127.0.0.1:8080` works in simulators, on Android emulators and phones on a cable, in browsers and in apps on the same computer. When another program has the port, the server takes the next free one, and the app is told.
- **With `--watch` and `--hot`** the server starts again when its own code has changed. A change of a screen leaves it alone, with everything it holds in memory.
- **With `uxide run web --phone`** everybody in your network can reach the server too, as they can the app.
- A server made with something else than `uxide::server` works as well, if it prints its address or listens where `[run.env]` says. It does not move to another port by itself.

In an `async fn main` with tokio, for example to connect to a database first, write `uxide::server::run(router, "127.0.0.1:8080").await`.

- **Put something before it that speaks HTTPS**, such as Caddy or nginx. The server speaks HTTP/1.1 without encryption. With nginx, streams need `proxy_buffering off;`.
- A release build of the app sends nothing to an `http://` address in `set_base_url`, only to `https://`: anybody in the same Wi-Fi could read along. For a server in a network of your own there is `http::allow_unencrypted()`.
- For a web app at another address than the server, `api::router(…).allow_origin("https://app.example.com")` answers what browsers ask before a request (CORS).
- A connection that says nothing for 30 seconds is closed, and a body that is too large is not read to its end.
- With Ctrl+C, or when the system tells it to end, the server takes no new requests and gives the open ones ten seconds. Streams end at once, and the apps open them again.
- The feature is built on `hyper` and `tokio`, and on nothing else. Without it, `uxide` has neither.

### In a web framework

A `Service` knows no web framework. It takes a `Request` and gives a `Response`, so it also fits into the one you have. With axum:

```rust,ignore (needs the crates axum and futures-util)
use axum::{Router, body::{Body, to_bytes}, extract::State, response::IntoResponse};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use futures_util::stream::unfold;
use uxide::rpc::{Refusal, Reply, Request, Service};

async fn api(State(service): State<Service>, asked: axum::extract::Request) -> impl IntoResponse {
    let (parts, body) = asked.into_parts();
    let mut request = Request::new(parts.method.as_str(), parts.uri.to_string());
    for (name, value) in &parts.headers {
        request = request.header(name.as_str(), value.to_str().unwrap_or_default());
    }
    // Not more than the service would take.
    let limit = service.body_limit(&request.url);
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

`answer_from` lets the server answer all waiting calls of the app, without a network. It connects its subscriptions too, and hands over what was sent until then:

```rust
# mod api {
#     use uxide::rpc;
#     pub mod todos {
#         use uxv::Uxv;
#         use uxide::rpc;
#         #[rpc::server]
#         use super::context::{App, Session};
#         #[derive(Clone, PartialEq, Uxv)]
#         pub struct Todo { pub id: u32, pub owner: String, pub title: String }
#         #[derive(Uxv, rpc::Error)]
#         pub enum AddError { Empty, TooLong { most: usize } }
#         #[rpc::query]
#         pub async fn list(app: App) -> rpc::Result<Vec<Todo>> { Ok(app.all.lock().unwrap().clone()) }
#         #[rpc::mutation]
#         pub async fn add(session: Session, title: String) -> rpc::Result<Todo, AddError> {
#             if title.is_empty() { return Err(AddError::Empty.into()); }
#             let todo = Todo { id: 1, owner: session.user, title };
#             session.app.all.lock().unwrap().push(todo.clone());
#             session.app.todos.send(todo.clone());
#             Ok(todo)
#         }
#         #[rpc::subscription]
#         pub async fn added(session: Session) -> rpc::Result<rpc::Feed<Todo>> {
#             Ok(session.app.todos.feed_of(move |todo| todo.owner == session.user))
#         }
#     }
#     #[rpc::server]
#     pub mod context {
#         use std::sync::{Arc, Mutex};
#         use uxide::rpc;
#         use super::todos::Todo;
#         #[rpc::root]
#         #[derive(Clone, Default)]
#         pub struct App { pub all: Arc<Mutex<Vec<Todo>>>, pub todos: rpc::Topic<Todo> }
#         pub struct Session { pub app: App, pub user: String }
#         #[rpc::middleware]
#         async fn session(app: App, request: &rpc::Request) -> rpc::Result<Session> {
#             let user = request.bearer().ok_or(rpc::Refusal::new(401, "Sign in first"))?;
#             Ok(Session { user: user.to_string(), app })
#         }
#     }
#     rpc::router! { todos: { list, add, added } }
# }
use uxide::headless::Headless;
use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    ux! {
        Button {
            on_click: async || if let Err(error) = api::todos::add("Buy bread".into()).await { alert("Not added", &error) },
            "Add"
        }
    }
}

let server = api::router(api::context::App::default());
let app = Headless::mount(App);
app.click("Add");
app.answer_from(&server);
assert_eq!(app.dialogs(), ["Not added: Sign in first"]);
```

`stream_lose("/rpc/todos.added")` cuts a subscription, and after `advance(1_000)` the next `answer_from` connects it again. For a call without an app there is `wait_for(server.answer(api::todos::list().into()))`, with `wait_for` from `uxide::headless`.

## Where the code goes

The example [`todos`](https://github.com/k18k/uxide/tree/main/examples/todos) is one crate: `src/lib.rs` is the app, `src/api.rs` has the router with the procedures in `src/api/`, and `src/main.rs` is the server, which `uxide run` starts with the app. `uxide new my-app --template server` starts with the same parts. Crates that only the server needs, such as one for a database, go under a `target` in `Cargo.toml`, so that they stay out of the app:

```toml
[target.'cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows)))'.dependencies]
sqlx = { version = "0.8", features = ["postgres", "runtime-tokio"] }
```

A test of Uxide builds an app for iOS, macOS, Android and the web, and fails if a body, a middleware or a crate of the server is in it.
