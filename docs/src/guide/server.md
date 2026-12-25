# One set of types for app and server

If your server is written in Rust too, describe its addresses once. Both sides use the description, so a renamed field stops both from compiling until they know the new name.

## The description

```rust,ignore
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
```

Arguments named in the address go there. The others go into its query for `GET` and `DELETE`, and into a JSON object in the body for `POST`, `PUT` and `PATCH`. A `None` is left out.

## The app

```rust,ignore
http::set_base_url("https://api.example.com");

let todos = query_endpoint(move || todos(open_only.get(), None));  // a query, like `query`

on_click: async move || match add_todo(title.get()).await {
    Ok(todo) => invalidate("/todos"),
    Err(error) => alert("Not added", &error),
}
```

The key of the query is the address with its values, such as `/todos/7`, so `invalidate("/todos")` refreshes everything under it. `query_endpoint_with` takes [options](data.md#options). `add_todo(…).send(|result| …)` works without async code, and `add_todo(…).into()` is a `Request` for a `mutation`.

## The server

The same names have the other side: `serve` takes what answers.

```rust,ignore
let service = Service::new()
    .on(todo::serve(async |id| find(id).ok_or(Refusal::new(404, "This todo is gone"))))
    .on(add_todo::serve_with(async |request: Request, title| { /* request.headers */ }));
```

The handler gets the arguments with their types and must return the type of the description. A request that does not fit is answered with 400 or 404. The message of a `Refusal` is the error in the app.

A `Service` knows no web framework. It takes a `Request` and gives a `Response`, so it fits into any. With axum:

```rust,ignore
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

let app = Router::new().fallback(api).with_state(service);
```

## Testing both together

```rust,ignore
let app = Headless::mount(App);
app.click("Add");
app.answer_from(&service);
assert_eq!(app.dialogs(), ["Not added: A todo needs a title"]);
```

`answer_from` lets the service answer all waiting requests, without a network.

## Where the code goes

The example [`todos`](https://github.com/k18k/uxide/tree/main/examples/todos) is one crate: `src/lib.rs` is the app, `src/main.rs` starts the server with `cargo run`. Crates that only the server needs go under a `target` in `Cargo.toml`, so that they stay out of the app:

```toml
[target.'cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))'.dependencies]
axum = "0.8"
```

In a larger project make three crates of it: the description, the app and the server.

The server depends on `uxide` for the description. On a server only its part for tests is compiled, without views of any platform.
