//! A server in the same project, called like functions: a procedure is one `async fn`, its name is
//! its address, and the app imports it.
//!
//! ```
//! mod api {
//!     use uxide::rpc;
//!
//!     pub mod todos {
//!         use uxv::Uxv;
//!         use uxide::rpc;
//!
//!         #[rpc::server]
//!         use super::context::{App, Session};
//!
//!         #[derive(Clone, PartialEq, Uxv)]
//!         pub struct Todo { pub id: u32, pub title: String }
//!
//!         #[derive(Uxv, rpc::Error)]
//!         pub enum AddError { Empty, TooLong { most: usize } }
//!
//!         // The first argument is the context, the others are the input.
//!         #[rpc::query]
//!         pub async fn list(app: App) -> rpc::Result<Vec<Todo>> {
//!             Ok(app.todos.lock().unwrap().clone())
//!         }
//!
//!         #[rpc::mutation]
//!         pub async fn add(session: Session, title: String) -> rpc::Result<Todo, AddError> {
//!             if title.is_empty() {
//!                 return Err(AddError::Empty.into());
//!             }
//!             let mut todos = session.app.todos.lock().unwrap();
//!             let todo = Todo { id: todos.len() as u32 + 1, title: format!("{title} ({})", session.user) };
//!             todos.push(todo.clone());
//!             Ok(todo)
//!         }
//!     }
//!
//!     // Only in the server.
//!     #[rpc::server]
//!     pub mod context {
//!         use std::sync::{Arc, Mutex};
//!         use uxide::rpc;
//!         use super::todos::Todo;
//!
//!         #[rpc::root]
//!         #[derive(Clone, Default)]
//!         pub struct App { pub todos: Arc<Mutex<Vec<Todo>>> }
//!
//!         pub struct Session { pub app: App, pub user: String }
//!
//!         // A procedure that takes a `Session` passes through here by itself.
//!         #[rpc::middleware]
//!         async fn session(app: App, request: &rpc::Request) -> rpc::Result<Session> {
//!             match request.bearer() {
//!                 Some("a-good-token") => Ok(Session { app, user: "Ada".into() }),
//!                 _ => Err(rpc::Refusal::new(401, "Sign in first").into()),
//!             }
//!         }
//!     }
//!
//!     rpc::router! {
//!         todos: { list, add },
//!     }
//! }
//!
//! use uxide::prelude::*;
//! use uxide::rpc::{self, mutation, query};
//! use api::todos::AddError;
//!
//! #[component]
//! fn Todos() -> impl IntoView {
//!     let all = query(api::todos::list);
//!     let add = mutation(api::todos::add);
//!     ux! {
//!         View {
//!             Button {
//!                 disabled: add.is_running(),
//!                 on_click: move || add.run("Buy bread".into()).then(|result| match result {
//!                     Ok(_) => invalidate(api::todos::list),
//!                     Err(rpc::Failed::Refused(AddError::Empty)) => alert("Not added", "Give it a title"),
//!                     Err(other) => alert("Not added", &other),
//!                 }),
//!                 "Add"
//!             }
//!             if let Load::Ready(all) = all.get() { for todo in all { Text { text: todo.title } } }
//!         }
//!     }
//! }
//!
//! // Both together in a test, without a network.
//! let app = uxide::headless::Headless::mount(Todos);
//! let server = api::router(Default::default());
//! app.click("Add");
//! app.answer_from(&server);
//! assert_eq!(app.dialogs(), ["Not added: Sign in first"]);
//! http::set_header("Authorization", Some("Bearer a-good-token"));
//! app.click("Add");
//! app.answer_from(&server);
//! assert_eq!(app.texts(), ["Buy bread (Ada)"]);
//! ```
//!
//! What the compiler refuses:
//!
//! - A call of a procedure that is not in the router:
//!
//!   ```compile_fail,E0277
//!   # mod api {
//!   #     use uxide::rpc;
//!   #     #[rpc::root]
//!   #     #[derive(Clone)]
//!   #     pub struct App;
//!   #     #[rpc::query]
//!   #     pub async fn there(app: App) -> rpc::Result<u32> { Ok(1) }
//!   #[rpc::query]
//!   pub async fn forgotten(app: App) -> rpc::Result<u32> { Ok(1) }
//!   #     rpc::router! { there }
//!   # }
//!   let answer = uxide::rpc::query(api::forgotten);
//!   ```
//!
//! - A context that no middleware makes:
//!
//!   ```compile_fail,E0277
//!   # use uxide::rpc;
//!   pub struct Session;
//!   #[rpc::query]
//!   pub async fn me(session: Session) -> rpc::Result<u32> { Ok(1) }
//!   ```
//!
//! - Two middlewares that make the same one:
//!
//!   ```compile_fail,E0119
//!   # use uxide::rpc;
//!   # #[rpc::root]
//!   # #[derive(Clone)]
//!   # pub struct App;
//!   # pub struct Session;
//!   #[rpc::middleware]
//!   async fn session(app: App) -> rpc::Result<Session> { Ok(Session) }
//!   #[rpc::middleware]
//!   async fn other(app: App) -> rpc::Result<Session> { Ok(Session) }
//!   ```
//!
//! - A wrong argument:
//!
//!   ```compile_fail,E0308
//!   # use uxide::rpc;
//!   # #[rpc::root]
//!   # #[derive(Clone)]
//!   # pub struct App;
//!   #[rpc::query]
//!   pub async fn double(app: App, number: u32) -> rpc::Result<u32> { Ok(number * 2) }
//!   # rpc::router! { double }
//!   let call = double("two");
//!   ```
//!
//! The [guide](https://docs.uxide.dev/guide/server.html) explains all of it.

mod call;
mod error;
// What follows is a part of servers and tests, and of no app.
#[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows)))]
mod alarm;
#[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows)))]
mod feeds;
#[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows)))]
mod rules;
#[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows)))]
mod service;
#[cfg(all(test, not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows))))]
mod tests;

pub use call::{
    Call, ErrorOf, Failed, Function, Messages, Mounted, Mutation, OutputOf, Procedure, Returned, Running, kind,
    mutation, query, query_options, value,
};
pub(crate) use call::{key_of, refusal, told_as_text};
pub use error::{Error, HasNoText, HasText, Never, OwnError, Refusal, Result, Text};
#[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows)))]
pub use feeds::{Chunks, Feed, Topic};
#[cfg(all(
    feature = "server",
    not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows))
))]
pub(crate) use service::report;
#[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows)))]
pub use service::{
    Context, End, Finished, Given, Limits, Next, Reply, RootOf, Serve, Service, Working, fed, made, on_server_error,
    passed, plain,
};

/// For the code that the macros write.
#[doc(hidden)]
pub use uxv;

pub use crate::platform::{Request, Response};
pub use crate::streams::{Subscription, subscription};
#[doc(hidden)]
#[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows)))]
pub use rules::{IsNotShared, IsShared, Rules, Said, SaysFailed, SaysOwn, SaysText, Shared};
pub use uxide_macros::{
    RpcError as Error, rpc_middleware as middleware, rpc_mutation as mutation, rpc_query as query, rpc_root as root,
    rpc_router as router, rpc_server as server, rpc_subscription as subscription,
};

/// What a subscription returns, from `Topic::feed`. An app knows only its name.
#[cfg(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows))]
pub struct Feed<T>(std::marker::PhantomData<fn() -> T>);

/// The code in it, in a server and in tests. An app contains nothing of it.
#[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows)))]
#[doc(hidden)]
#[macro_export]
macro_rules! __on_server {
    ($($code:tt)*) => { $($code)* };
}

#[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows)))]
#[doc(hidden)]
#[macro_export]
macro_rules! __in_app {
    ($($code:tt)*) => {};
}

#[cfg(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows))]
#[doc(hidden)]
#[macro_export]
macro_rules! __on_server {
    ($($code:tt)*) => {};
}

#[cfg(any(target_os = "ios", target_os = "android", target_family = "wasm", uxide_gtk, uxide_windows))]
#[doc(hidden)]
#[macro_export]
macro_rules! __in_app {
    ($($code:tt)*) => { $($code)* };
}
