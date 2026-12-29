# Sessions

This page writes out signing in with a server of your own: the procedures `sign_in`, `sign_out` and `me`, the middleware that checks who is asking, and the app that keeps the token.

Uxide has no session system. What follows is code to copy into your project and to change. Read [The RPC server](server.md) first. For signing in with Google, Apple and others, see [Signing in](sign-in.md); your server then starts the same kind of session.

## The procedures

```rust
# mod api {
#     use uxide::rpc;
#     pub mod account {
// api/account.rs
use serde::{Deserialize, Serialize};
use uxide::rpc;

#[rpc::server]
use super::context::{App, Session, check, new_token};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct User {
    pub name: String,
}

/// The answer is the token of the new session.
#[rpc::mutation]
pub async fn sign_in(app: App, email: String, password: String) -> rpc::Result<String> {
    // The same words for both, so that nobody finds out who has an account.
    let wrong = rpc::Refusal::new(403, "The email or the password is wrong");
    let user = check(&email, &password).await.ok_or(wrong)?;
    let token = new_token();
    app.sessions.lock().unwrap().insert(token.clone(), user);
    Ok(token)
}

#[rpc::mutation]
pub async fn sign_out(session: Session) -> rpc::Result<()> {
    session.app.sessions.lock().unwrap().remove(&session.token);
    Ok(())
}

/// Who is signed in.
#[rpc::query]
pub async fn me(session: Session) -> rpc::Result<User> {
    Ok(session.user)
}
#     }
#     #[rpc::server]
#     pub mod context {
// api/context.rs
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

# use uxide::rpc;
use super::account::User;

#[rpc::root]
#[derive(Clone, Default)]
pub struct App {
    /// The open sessions by their token. For you this is a table in the database, with
    /// the hash of the token in place of the token, and the time when it ends.
    pub sessions: Arc<Mutex<HashMap<String, User>>>,
}

/// What a procedure gets that is only for those who have signed in.
pub struct Session {
    pub app: App,
    pub user: User,
    pub token: String,
}

#[rpc::middleware]
async fn session(app: App, request: &rpc::Request) -> rpc::Result<Session> {
    let token = request.bearer().unwrap_or_default().to_string();
    let user = app.sessions.lock().unwrap().get(&token).cloned();
    let user = user.ok_or(rpc::Refusal::new(401, "Sign in first"))?;
    Ok(Session { app, user, token })
}

/// The user with this password, or `None`.
pub async fn check(email: &str, password: &str) -> Option<User> {
#     let hash_fits = password == "correct horse";
    // Compare with a hash from the crate `argon2`, never with the password itself.
    (email == "ada@example.com" && hash_fits).then(|| User { name: "Ada".into() })
}

/// 32 random bytes from the system, for you with the crate `getrandom`.
pub fn new_token() -> String {
#     "a-long-random-text".to_string()
# }
# const _: &str = stringify! {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).expect("the system has no random numbers");
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
# };
# #[cfg(any())]
# fn shown() {
}
#     }
#     rpc::router! { account: { sign_in, sign_out, me } }
# }
# use api::account::{User, me, sign_in, sign_out};
# use uxide::rpc::Request;
# let service = api::router(Default::default());
# let ask = |request: Request| uxide::headless::wait_for(service.answer(request));
# assert_eq!(ask(me().into()).status, 401);
# assert_eq!(ask(sign_in("ada@example.com".into(), "x".into()).into()).status, 403);
# let token: String = ask(sign_in("ada@example.com".into(), "correct horse".into()).into()).json().unwrap();
# let token = format!("Bearer {token}");
# assert_eq!(ask(me().header("Authorization", &token).into()).json(), Ok(User { name: "Ada".into() }));
# assert_eq!(ask(sign_out().header("Authorization", &token).into()).status, 200);
# assert_eq!(ask(me().header("Authorization", &token).into()).status, 401);
```

Every other procedure that needs a user takes the `Session` too, and so passes through the check.

- **Limit how often somebody may try.** A middleware that makes a context for `sign_in` alone can count the attempts for an address, and answer with 429.
- **Let sessions end**, for example 30 days after they were last used, and all of them when the password changes.

## The app

The token lives in [`Secrets`](files.md#secrets), which are the Keychain and the Keystore, and never in `storage`:

```rust
# mod api {
#     use uxide::rpc;
#     pub mod account {
#         use serde::{Deserialize, Serialize};
#         use uxide::rpc;
#         #[rpc::server]
#         use super::context::{App, Session};
#         #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#         pub struct User { pub name: String }
#         #[rpc::mutation]
#         pub async fn sign_in(app: App, email: String, password: String) -> rpc::Result<String> { Ok("token".into()) }
#         #[rpc::mutation]
#         pub async fn sign_out(session: Session) -> rpc::Result<()> { Ok(()) }
#         #[rpc::query]
#         pub async fn me(session: Session) -> rpc::Result<User> { Ok(User { name: "Ada".into() }) }
#     }
#     #[rpc::server]
#     pub mod context {
#         use uxide::rpc;
#         #[rpc::root]
#         #[derive(Clone)]
#         pub struct App;
#         pub struct Session;
#         #[rpc::middleware]
#         async fn session(_: App) -> rpc::Result<Session> { Ok(Session) }
#     }
#     rpc::router! { account: { sign_in, sign_out, me } }
# }
use api::account::{self, User};
use uxide::prelude::*;

#[derive(Clone, PartialEq)]
enum Account {
    Unknown,
    SignedOut,
    SignedIn(User),
}

fn use_token(token: Option<&str>) {
    http::set_header("Authorization", token.map(|token| format!("Bearer {token}")).as_deref());
}

/// At the start of the app: is there a session, and is it still good?
async fn restore(state: Signal<Account>) {
    let Some(token) = Secrets::get("token").await else {
        return state.set(Account::SignedOut);
    };
    use_token(Some(&token));
    match account::me().await {
        Ok(user) => state.set(Account::SignedIn(user)),
        // Without a connection the token may be fine, so it is kept.
        Err(_) => state.set(Account::SignedOut),
    }
}

async fn sign_in_with(email: String, password: String, state: Signal<Account>) -> Result<(), String> {
    let token = account::sign_in(email, password).await?;
    use_token(Some(&token));
    state.set(Account::SignedIn(account::me().await?));
    Secrets::set("token", token).await;
    Ok(())
}

async fn sign_out(state: Signal<Account>) {
    // Also without a connection: on this phone the session is over.
    let _ = account::sign_out().await;
    use_token(None);
    Secrets::remove("token").await;
    uxide::clear_cache(); // what the last user has seen is not for the next one
    state.set(Account::SignedOut);
}

#[component]
fn App() -> impl IntoView {
    let state = signal(Account::Unknown);
    let (email, password) = (signal(String::new()), signal(String::new()));
    spawn(restore(state));
    ux! {
        View {
            match state.get() {
                Account::Unknown => { Spinner {} }
                Account::SignedOut => {
                    TextInput { value: email, placeholder: "Email" }
                    TextInput { value: password, placeholder: "Password", secure: true }
                    Button {
                        on_click: async move || {
                            if let Err(error) = sign_in_with(email.get(), password.get(), state).await {
                                alert("Not signed in", &error);
                            }
                        },
                        "Sign in"
                    }
                }
                Account::SignedIn(user) => {
                    Text { text: format!("Hello {}", user.name) }
                    Button { on_click: async move || sign_out(state).await, "Sign out" }
                }
            }
        }
    }
}
# let app = uxide::headless::Headless::mount(App);
# app.reply_native("Secrets.get", None::<String>);
# app.type_text("Email", "ada@example.com");
# app.type_text("Password", "correct horse");
# app.click("Sign in");
# let service = api::router(api::context::App);
# app.answer_from(&service);
# assert_eq!(app.texts(), ["Hello Ada"]);
# assert_eq!(app.sent_requests()[1].bearer(), Some("token"));
# app.click("Sign out");
# app.answer_from(&service);
# app.reply_native("Secrets.remove", ());
# assert!(app.texts().is_empty());
```

- `http::set_header` sends the token only to the server of `http::set_base_url`, also with every [subscription](server.md#subscriptions).
- In a browser there is no Keychain: every script on the page can read `Secrets`. A cookie with `HttpOnly` is safer there. It needs a middleware that reads the cookie, and the app and the server at the same address.
- `uxide new my-app --template sign-in` starts with screens for all this.
