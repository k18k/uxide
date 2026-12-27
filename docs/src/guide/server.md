# One set of types for app and server

This page shows how an app and its server, both in Rust, share one description of the addresses and their types. Since 0.1.2.

A renamed field stops both from compiling until they know the new name.

## The description

```rust
// api.rs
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
# assert_eq!(todos(true, None).key(), "/todos?open_only=true");
```

Arguments named in the address go there. The others go into its query for `GET` and `DELETE`, and into a JSON object in the body for `POST`, `PUT` and `PATCH`. A `None` is left out.

## The app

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

The key of the query is the address with its values, such as `/todos/7`, so `invalidate("/todos")` refreshes everything under it. `query_endpoint_with` takes [options](data.md#options). `add_todo(…).send(|result| …)` works without async code, and `add_todo(…).into()` is a `Request` for a `mutation`.

## The server

The same names have the other side: `serve` takes what answers.

```rust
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
use api::{Todo, add_todo, todo};
use uxide::{Refusal, Request, Service};

pub fn service() -> Service {
    Service::new()
        .on(todo::serve(async |id| match id {
            7 => Ok(Todo { id, title: "Buy bread".to_string() }), // from your database
            _ => Err(Refusal::new(404, "This todo is gone")),
        }))
        .on(add_todo::serve_with(async |request: Request, title| {
            if !request.headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("authorization")) {
                return Err(Refusal::new(401, "Sign in first"));
            }
            Ok(Todo { id: 8, title })
        }))
}
# let answer = uxide::headless::wait_for(service().answer(Request::get("/todos/7")));
# assert_eq!((answer.status, answer.text().as_str()), (200, r#"{"id":7,"title":"Buy bread"}"#));
# assert_eq!(uxide::headless::wait_for(service().answer(Request::get("/todos/8"))).status, 404);
```

The handler gets the arguments with their types and must return the type of the description; `serve_with` hands it the whole request first, for its headers. A request that does not fit is answered with 400 or 404. The message of a `Refusal` is the error in the app.

A `Service` knows no web framework. It takes a `Request` and gives a `Response`, so it fits into any. With axum:

```rust,ignore (needs the crate axum)
use axum::{Router, body::Bytes, extract::State, response::IntoResponse};
use axum::http::{HeaderMap, Method, StatusCode, Uri, header::CONTENT_TYPE};
use uxide::{Request, Service};

async fn api(
    State(service): State<Service>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let mut request = Request::new(method.as_str(), uri.to_string());
    for (name, value) in &headers {
        request = request.header(name.as_str(), value.to_str().unwrap_or_default());
    }
    request.body = Some(body.to_vec());
    let answer = service.answer(request).await;
    let status = StatusCode::from_u16(answer.status).unwrap();
    (status, [(CONTENT_TYPE, "application/json")], answer.body)
}

fn router(service: Service) -> Router {
    Router::new().fallback(api).with_state(service)
}
```

## Testing both together

`answer_from` lets the service answer all waiting requests of the app, without a network:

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

let service = Service::new().on(add_todo::serve(async |title: String| {
    if title.is_empty() { Err(Refusal::new(400, "A todo needs a title")) } else { Ok(1) }
}));
let app = Headless::mount(App);
app.click("Add");
app.answer_from(&service);
assert_eq!(app.dialogs(), ["Not added: A todo needs a title"]);
```

## Where the code goes

The example [`todos`](https://github.com/k18k/uxide/tree/main/examples/todos) is one crate: `src/lib.rs` is the app, `src/main.rs` starts the server with `cargo run`. `uxide new my-app --template server` starts with the same parts. Since 0.2. Crates that only the server needs go under a `target` in `Cargo.toml`, so that they stay out of the app:

```toml
[target.'cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))'.dependencies]
axum = "0.8"
```

In a larger project make three crates of it: the description, the app and the server.

The server depends on `uxide` for the description. On a server only its part for tests is compiled, without views of any platform.
