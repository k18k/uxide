# Sessions

This page writes out signing in with a server of your own: the endpoints `login`, `logout` and `session`, the step that checks who is asking, and the app that keeps the token. Since 0.4.

Uxide has no session system. What follows is code to copy into your project and to change. Read [One set of types for app and server](server.md) first. For signing in with Google, Apple and others, see [Signing in](sign-in.md); your server then starts the same kind of session.

## The description

```rust
// api.rs
use serde::{Deserialize, Serialize};
use uxide::endpoint;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct User {
    pub name: String,
}

/// The answer is the token of the new session.
#[endpoint(POST, "/login")]
pub fn login(email: String, password: String) -> String;

#[endpoint(POST, "/logout")]
pub fn logout();

/// Who is signed in.
#[endpoint(GET, "/session")]
pub fn session() -> User;
```

## The server

```rust
# mod api {
#     use serde::{Deserialize, Serialize};
#     use uxide::endpoint;
#     #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#     pub struct User { pub name: String }
#     #[endpoint(POST, "/login")]
#     pub fn login(email: String, password: String) -> String;
#     #[endpoint(POST, "/logout")]
#     pub fn logout();
#     #[endpoint(GET, "/session")]
#     pub fn session() -> User;
# }
// server.rs
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use api::{User, login, logout, session};
use uxide::{Layer, Next, Refusal, Request, Response, Service};

/// The open sessions by their token. For you this is a table in the database, with
/// the hash of the token in place of the token, and the time when it ends.
#[derive(Clone, Default)]
pub struct Sessions(Arc<Mutex<HashMap<String, User>>>);

/// What handlers of the layer `signed_in` get.
pub struct Session {
    pub user: User,
    token: String,
    sessions: Sessions,
}

pub async fn require_session(sessions: Sessions, request: &Request, next: Next<Session>) -> Response {
    let token = request.bearer().unwrap_or_default().to_string();
    let user = sessions.0.lock().unwrap().get(&token).cloned();
    match user {
        Some(user) => next.run(Session { user, token, sessions }).await,
        None => Refusal::new(401, "Sign in first").into(),
    }
}

/// The user with this password, or `None`.
async fn check(email: &str, password: &str) -> Option<User> {
#     let hash_fits = password == "correct horse";
    // Compare with a hash from the crate `argon2`, never with the password itself.
    (email == "ada@example.com" && hash_fits).then(|| User { name: "Ada".into() })
}

/// 32 random bytes from the system, for you with the crate `getrandom`.
fn new_token() -> String {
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

pub fn service() -> Service {
    let public = Layer::with(Sessions::default());
    let signed_in = public.step(require_session);

    Service::new()
        .on(login::serve_in(&public, async |sessions: Sessions, email: String, password: String| {
            // The same words for both, so that nobody finds out who has an account.
            let user = check(&email, &password).await.ok_or(Refusal::new(403, "The email or the password is wrong"))?;
            let token = new_token();
            sessions.0.lock().unwrap().insert(token.clone(), user);
            Ok(token)
        }))
        .on(logout::serve_in(&signed_in, async |session: Session| {
            session.sessions.0.lock().unwrap().remove(&session.token);
            Ok(())
        }))
        .on(session::serve_in(&signed_in, async |session| Ok(session.user)))
}
# let service = service();
# let ask = |request: Request| uxide::headless::wait_for(service.answer(request));
# assert_eq!(ask(session().into()).status, 401);
# assert_eq!(ask(login("ada@example.com".into(), "x".into()).into()).status, 403);
# let token: String = ask(login("ada@example.com".into(), "correct horse".into()).into()).json().unwrap();
# let token = format!("Bearer {token}");
# assert_eq!(ask(session().header("Authorization", &token).into()).json(), Ok(User { name: "Ada".into() }));
# assert_eq!(ask(logout().header("Authorization", &token).into()).status, 200);
# assert_eq!(ask(session().header("Authorization", &token).into()).status, 401);
```

Every other endpoint that needs a user goes through `&signed_in` too, and its handler starts with the `Session`.

- **Limit how often somebody may try.** A step before `login` can count the attempts for an address, and answer with 429.
- **Let sessions end**, for example 30 days after they were last used, and all of them when the password changes.

## The app

The token lives in [`Secrets`](files.md#secrets), which are the Keychain and the Keystore, and never in `storage`:

```rust
# mod api {
#     use serde::{Deserialize, Serialize};
#     use uxide::endpoint;
#     #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#     pub struct User { pub name: String }
#     #[endpoint(POST, "/login")]
#     pub fn login(email: String, password: String) -> String;
#     #[endpoint(POST, "/logout")]
#     pub fn logout();
#     #[endpoint(GET, "/session")]
#     pub fn session() -> User;
# }
use api::{User, login, logout, session};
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
async fn restore(account: Signal<Account>) {
    let Some(token) = Secrets::get("token").await else {
        return account.set(Account::SignedOut);
    };
    use_token(Some(&token));
    match session().await {
        Ok(user) => account.set(Account::SignedIn(user)),
        // Without a connection the token may be fine, so it is kept.
        Err(_) => account.set(Account::SignedOut),
    }
}

async fn sign_in_with(email: String, password: String, account: Signal<Account>) -> Result<(), String> {
    let token = login(email, password).await?;
    use_token(Some(&token));
    account.set(Account::SignedIn(session().await?));
    Secrets::set("token", token).await;
    Ok(())
}

async fn sign_out(account: Signal<Account>) {
    // Also without a connection: on this phone the session is over.
    let _ = logout().await;
    use_token(None);
    Secrets::remove("token").await;
    uxide::clear_cache(); // what the last user has seen is not for the next one
    account.set(Account::SignedOut);
}

#[component]
fn App() -> impl IntoView {
    let account = signal(Account::Unknown);
    let (email, password) = (signal(String::new()), signal(String::new()));
    spawn(restore(account));
    ux! {
        View {
            match account.get() {
                Account::Unknown => { Spinner {} }
                Account::SignedOut => {
                    TextInput { value: email, placeholder: "Email" }
                    TextInput { value: password, placeholder: "Password", secure: true }
                    Button {
                        on_click: async move || {
                            if let Err(error) = sign_in_with(email.get(), password.get(), account).await {
                                alert("Not signed in", &error);
                            }
                        },
                        "Sign in"
                    }
                }
                Account::SignedIn(user) => {
                    Text { text: format!("Hello {}", user.name) }
                    Button { on_click: async move || sign_out(account).await, "Sign out" }
                }
            }
        }
    }
}
# use uxide::{Layer, Service};
# let app = uxide::headless::Headless::mount(App);
# app.reply_native("Secrets.get", None::<String>);
# app.type_text("Email", "ada@example.com");
# app.type_text("Password", "correct horse");
# app.click("Sign in");
# let service = Service::new()
#     .on(login::serve_in(&Layer::new(), async |(), _, _| Ok("token".to_string())))
#     .on(logout::serve_in(&Layer::new(), async |()| Ok(())))
#     .on(session::serve_in(&Layer::new(), async |()| Ok(User { name: "Ada".into() })));
# app.answer_from(&service);
# assert_eq!(app.texts(), ["Hello Ada"]);
# assert_eq!(app.sent_requests()[1].bearer(), Some("token"));
# app.click("Sign out");
# app.answer_from(&service);
# app.reply_native("Secrets.remove", ());
# assert!(app.texts().is_empty());
```

- `http::set_header` sends the token only to the server of `http::set_base_url`, also with every [stream](server.md#streams).
- In a browser there is no Keychain: every script on the page can read `Secrets`. A cookie with `HttpOnly` is safer there. It needs a step that reads the cookie, and the app and the server at the same address.
- `uxide new my-app --template sign-in` starts with screens for all this.
