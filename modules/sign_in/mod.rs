//! Signing in with an account that the user has somewhere else.
//!
//! ```
//! use uxide::prelude::*;
//!
//! async fn enter() -> Result<(), String> {
//!     let provider = OAuth::new("https://id.example.com/authorize", "my-client").redirect("notes://signed-in");
//!     let tokens = sign_in(provider.scopes(["openid", "profile"])).await?.exchange("https://id.example.com/token").await?;
//!     Secrets::set("session", serde_json::to_string(&tokens).unwrap_or_default()).await;
//!     Ok(())
//! }
//! ```

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Value, json};
use uxide_macros::native_module;

use crate::context::Context;
use crate::platform::{Request, Response, platform, timestamp};
use crate::router::{decode, encode};
use crate::tasks::{Reply, reply};

#[cfg(uxide_gtk)]
mod gtk;
#[cfg(uxide_windows)]
mod windows;

#[native_module(ios = "UxideSignIn", android = "dev.uxide.SignIn", web = "UxideSignIn", gtk = gtk, windows = windows, mac)]
trait SignIn {
    /// Adds a state and a challenge to `url`, opens it, and answers with the
    /// address that the page went to in the end, or with `null` if the user closed
    /// it. With `plain` it opens `url` as it is.
    fn open(url: String, redirect: String, fresh: bool, plain: bool) -> Result<Value, String>;
}

/// Where the user signs in; see [`sign_in`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OAuth {
    authorize: String,
    client: String,
    redirect: String,
    scopes: String,
    more: Vec<(String, String)>,
    fresh: bool,
}

impl OAuth {
    /// The provider's address for signing in, and the id it gave to your app.
    pub fn new(authorize: impl Into<String>, client_id: impl Into<String>) -> Self {
        OAuth {
            authorize: authorize.into(),
            client: client_id.into(),
            redirect: String::new(),
            scopes: String::new(),
            more: Vec::new(),
            fresh: false,
        }
    }

    /// Where the provider sends the user on a phone when they are done, such as
    /// `notes://signed-in`, with `scheme = "notes"` in `uxide.toml`. In a browser
    /// it is always the address of the app itself. The provider has to know both.
    pub fn redirect(mut self, address: impl Into<String>) -> Self {
        self.redirect = address.into();
        self
    }

    /// What the app wants to know or to do, in the words of the provider.
    pub fn scopes<S: AsRef<str>>(mut self, scopes: impl IntoIterator<Item = S>) -> Self {
        for scope in scopes {
            if !self.scopes.is_empty() {
                self.scopes.push(' ');
            }
            self.scopes.push_str(scope.as_ref());
        }
        self
    }

    /// Something more that this provider wants in its address.
    pub fn parameter(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.more.push((name.into(), value.into()));
        self
    }

    /// Whether the page forgets who is signed in at the provider, so that the user
    /// can choose another account. iOS then does not ask before it opens the page. On
    /// Android and in browsers the provider decides; many understand
    /// `parameter("prompt", "select_account")`.
    pub fn fresh(mut self, fresh: bool) -> Self {
        self.fresh = fresh;
        self
    }

    fn address(&self) -> String {
        let mut address = self.authorize.clone();
        address.push(if address.contains('?') { '&' } else { '?' });
        address.push_str("response_type=code&");
        let own = [("client_id", &self.client), ("scope", &self.scopes)];
        let more = self.more.iter().map(|(name, value)| (name.as_str(), value));
        address.push_str(&form(own.into_iter().chain(more).filter(|(_, value)| !value.is_empty())));
        address
    }
}

fn form<'a, V: AsRef<str> + 'a>(fields: impl Iterator<Item = (&'a str, V)>) -> String {
    let pairs: Vec<_> = fields.map(|(name, value)| format!("{}={}", encode(name), encode(value.as_ref()))).collect();
    pairs.join("&")
}

/// Why the user is not signed in. As a `String`, with `?`, it is a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInError {
    /// The user closed the page. Say nothing about it.
    Cancelled,
    Failed(String),
}

impl fmt::Display for SignInError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SignInError::Cancelled => f.write_str("The sign-in was cancelled"),
            SignInError::Failed(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for SignInError {}

impl From<SignInError> for String {
    fn from(error: SignInError) -> Self {
        error.to_string()
    }
}

/// What the provider has answered. It is worth nothing without `verifier`, works
/// once, and only for a few minutes.
#[derive(Debug, Clone, PartialEq, Eq, uxv::Uxv)]
pub struct Code {
    pub code: String,
    /// Proves that whoever has the code also started the sign-in (PKCE).
    pub verifier: String,
    /// The address the provider sent the user to.
    pub redirect: String,
    pub client_id: String,
}

impl Code {
    /// Gets the tokens from the provider's address for them. If the provider
    /// wants a secret of your app for that, send the code, the `verifier` and the
    /// `redirect` to your own server instead: an app cannot keep a secret.
    pub fn exchange(&self, url: impl Into<String>) -> Reply<Result<Tokens, String>> {
        let fields = [
            ("grant_type", "authorization_code"),
            ("code", &self.code),
            ("code_verifier", &self.verifier),
            ("redirect_uri", &self.redirect),
            ("client_id", &self.client_id),
        ];
        ask(url.into(), form(fields.into_iter()), None)
    }
}

/// What the app shows to servers instead of a password.
#[derive(Debug, Clone, PartialEq, uxv::Uxv)]
#[uxv(loose)]
pub struct Tokens {
    /// For the header `Authorization: Bearer …`.
    pub access: String,
    /// For new tokens, without the user.
    pub refresh: Option<String>,
    /// Who the user is, as a JWT, with the scope `openid`. Have your server check
    /// it.
    pub id: Option<String>,
    /// When `access` ends, in milliseconds since 1970.
    pub expires_at: Option<f64>,
}

impl Tokens {
    /// Whether `access` can still be used for a minute.
    pub fn is_fresh(&self) -> bool {
        self.expires_at.is_none_or(|end| end - timestamp() > 60_000.0)
    }

    /// Gets new ones. Keep what comes: many providers take a refresh token once.
    pub fn renew(&self, url: impl Into<String>, client_id: &str) -> Reply<Result<Tokens, String>> {
        let refresh = self.refresh.clone().unwrap_or_default();
        let fields = [("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", client_id)];
        ask(url.into(), form(fields.into_iter()), self.refresh.clone())
    }
}

fn ask(url: String, body: String, old: Option<String>) -> Reply<Result<Tokens, String>> {
    // The headers that the app gives to its own server are nothing for this one.
    let request = Request::post(url).header("Accept", "application/json");
    let request = request.body("application/x-www-form-urlencoded", body.into_bytes());
    let context = Context::current();
    reply(|done| {
        let read_answer = move |answer: Result<Response, String>| {
            answer.and_then(|answer| {
                let value: Value = serde_json::from_slice(&answer.body).unwrap_or_default();
                read(&value, old).ok_or_else(|| {
                    let reason = value["error_description"].as_str().or(value["error"].as_str());
                    reason.map_or_else(|| format!("The provider answered {}", answer.status), str::to_string)
                })
            })
        };
        platform().http(request, Box::new(move |answer| context.run(|| done(read_answer(answer)))));
    })
}

fn read(value: &Value, old: Option<String>) -> Option<Tokens> {
    let text = |name: &str| value[name].as_str().map(str::to_string);
    // Some write the seconds as a text.
    let seconds = value["expires_in"].as_f64().or_else(|| value["expires_in"].as_str()?.parse().ok());
    Some(Tokens {
        access: text("access_token")?,
        refresh: text("refresh_token").or(old),
        id: text("id_token"),
        expires_at: seconds.map(|seconds| timestamp() + seconds * 1000.0),
    })
}

impl Serialize for Tokens {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let Tokens { access, refresh, id, expires_at } = self;
        json!({ "access": access, "refresh": refresh, "id": id, "expires_at": expires_at }).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Tokens {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let text = |name: &str| value[name].as_str().map(str::to_string);
        Ok(Tokens {
            access: text("access").ok_or_else(|| serde::de::Error::custom("tokens without `access`"))?,
            refresh: text("refresh"),
            id: text("id"),
            expires_at: value["expires_at"].as_f64(),
        })
    }
}

/// Lets the user sign in at a provider that speaks OAuth 2 or OpenID Connect, in
/// the browser of the system, where they may be signed in already and where the
/// app cannot see their password.
///
/// ```
/// use uxide::prelude::*;
/// use uxide::sign_in::SignInError;
///
/// #[component]
/// fn Welcome(status: Signal<String>) -> impl IntoView {
///     let provider = || OAuth::new("https://id.example.com/authorize", "my-client").redirect("notes://signed-in");
///     ux! {
///         Button {
///             on_click: async move || match sign_in(provider().scopes(["profile"])).await {
///                 Ok(code) => status.set(code.code), // your server takes it from here
///                 Err(SignInError::Cancelled) => {}
///                 Err(SignInError::Failed(reason)) => status.set(reason),
///             },
///             "Sign in"
///         }
///     }
/// }
/// # let status = signal(String::new());
/// # let app = uxide::headless::Headless::mount(move || ux! { Welcome { status: status } });
/// # app.click("Sign in");
/// # app.sign_in("https://app.example.com/?code=abc");
/// # assert_eq!(status.get(), "abc");
/// ```
///
/// The state and the proof (PKCE, `S256`) are made and checked by Uxide. On iOS the
/// page is a window of the system, on Android a tab of the browser over the app, and
/// on the web a popup, so call it from a handler of a tap.
pub fn sign_in(provider: OAuth) -> Reply<Result<Code, SignInError>> {
    let (url, client_id) = (provider.address(), provider.client);
    reply(|done| {
        SignIn::open(url, provider.redirect, provider.fresh, false).then(move |answer| {
            done(match answer {
                Ok(Value::Null) => Err(SignInError::Cancelled),
                Ok(answer) => finish(&answer, client_id),
                Err(reason) => Err(SignInError::Failed(reason)),
            });
        });
    })
}

/// Shows an address that somebody else has made in the same window of the system, and gives
/// back the one that the page went to in the end: for an SDK that speaks OAuth itself, or for
/// a way to sign in that is none, such as SAML or the SSO of Matrix.
///
/// `redirect` is where the page sends the user when they are done, such as
/// `notes://signed-in`, with `scheme = "notes"` in `uxide.toml`. It has to stand in the address
/// already, and in a browser it is the address of the app itself.
///
/// ```
/// use uxide::prelude::*;
///
/// async fn enter(address: String) -> Result<String, String> {
///     let back = sign_in_at(address, "notes://signed-in").await?;
///     // The one who made the address knows what stands in this one, and checks it.
///     Ok(back)
/// }
/// # let back = signal(String::new());
/// # let app = uxide::headless::Headless::mount(move || ux! {
/// #     Button { on_click: async move || back.set(enter("https://id.example.com/sso".into()).await.unwrap_or_default()), "Go" }
/// # });
/// # app.click("Go");
/// # app.sign_in("notes://signed-in?loginToken=abc");
/// # assert_eq!(back.get(), "notes://signed-in?loginToken=abc");
/// ```
///
/// Uxide adds nothing to the address and checks nothing in the answer: a state and a proof
/// (PKCE) are up to whoever made it. For everything else there is [`sign_in`].
pub fn sign_in_at(address: impl Into<String>, redirect: impl Into<String>) -> Reply<Result<String, SignInError>> {
    reply(|done| {
        SignIn::open(address.into(), redirect.into(), false, true).then(move |answer| {
            done(match answer {
                Ok(Value::Null) => Err(SignInError::Cancelled),
                Ok(answer) => Ok(answer["url"].as_str().unwrap_or_default().to_string()),
                Err(reason) => Err(SignInError::Failed(reason)),
            });
        });
    })
}

fn finish(answer: &Value, client_id: String) -> Result<Code, SignInError> {
    let text = |name: &str| answer[name].as_str().unwrap_or_default().to_string();
    let url = text("url");
    let query = url.split('#').next().and_then(|url| url.split_once('?')).map_or("", |(_, query)| query);
    let value = |wanted: &str| {
        let mut pairs = query.split('&').filter_map(|pair| pair.split_once('='));
        pairs.find(|(name, _)| *name == wanted).map(|(_, value)| decode(value, true))
    };
    let failed = |reason: &str| Err(SignInError::Failed(reason.to_string()));
    if value("state").as_deref() != Some(text("state").as_str()) {
        return failed("The answer does not belong to this sign-in");
    }
    if let Some(error) = value("error") {
        if error == "access_denied" {
            return Err(SignInError::Cancelled);
        }
        return failed(&value("error_description").unwrap_or(error));
    }
    match value("code") {
        Some(code) => Ok(Code { code, verifier: text("verifier"), redirect: text("redirect"), client_id }),
        None => failed("The provider sent no code"),
    }
}

/// Who signed in with [`AppleSignIn`].
#[derive(Debug, Clone, PartialEq, Eq, Default, uxv::Uxv)]
#[uxv(loose)]
pub struct AppleUser {
    /// The same for this user in all apps of your team.
    pub user: String,
    /// A JWT. Your server checks it with the keys of Apple, and that it has the
    /// `nonce` in it.
    pub identity_token: String,
    /// For your server, to get tokens from Apple. It ends after five minutes.
    pub code: String,
    /// Only the first time: keep it. It can be an address of Apple that passes mail
    /// on.
    pub email: Option<String>,
    /// Only the first time, and only if the user wants to.
    pub name: Option<String>,
}

impl<'de> Deserialize<'de> for AppleUser {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let text = |name: &str| value[name].as_str().filter(|text| !text.is_empty()).map(str::to_string);
        Ok(AppleUser {
            user: text("user").ok_or_else(|| serde::de::Error::custom("no `user`"))?,
            identity_token: text("identityToken").unwrap_or_default(),
            code: text("code").unwrap_or_default(),
            email: text("email"),
            name: text("name"),
        })
    }
}

/// Sign in with Apple, with the window of iOS. Apple wants it in apps that offer
/// signing in with other companies.
///
/// ```
/// use uxide::prelude::*;
/// use uxide::sign_in::AppleSignIn;
///
/// async fn enter(nonce: String, user: Signal<String>) -> Result<(), String> {
///     // `None` if the user closed the window. Elsewhere use `sign_in`.
///     if let Some(apple) = AppleSignIn::ask(nonce).or(|| Ok(None)).await? {
///         user.set(apple.user); // and send `apple.identity_token` to your server
///     }
///     Ok(())
/// }
/// ```
///
/// It needs `"com.apple.developer.applesignin" = ["Default"]` under
/// `[ios.entitlements]` in `uxide.toml`, and a `team`.
#[native_module(ios = "UxideAppleSignIn", mac)]
pub trait AppleSignIn {
    /// `nonce` is a text that your server made up for this one time. It comes back
    /// inside of the token.
    fn ask(nonce: String) -> Result<Option<AppleUser>, String>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headless::Headless;
    use crate::prelude::*;

    fn try_with(answer: &str) -> String {
        let status = signal(String::new());
        let app = Headless::mount(move || {
            let provider = || OAuth::new("https://id.example.com/authorize", "me & you").redirect("notes://in");
            ux! {
                Button {
                    on_click: async move || {
                        let provider = provider().scopes(["a", "b"]).parameter("prompt", "login");
                        status.set(match sign_in(provider).await {
                            Ok(code) => format!("{} {}", code.code, code.redirect),
                            Err(error) => format!("{error:?}"),
                        });
                    },
                    "Sign in"
                }
            }
        });
        app.click("Sign in");
        let wanted =
            "https://id.example.com/authorize?response_type=code&client_id=me%20%26%20you&scope=a%20b&prompt=login";
        assert!(app.native_calls()[0].contains(wanted), "{:?}", app.native_calls());
        app.sign_in(answer);
        status.get()
    }

    #[test]
    fn the_answer_of_a_provider_is_read_and_its_state_is_checked() {
        assert_eq!(try_with("notes://in?code=a%2Fb"), "a/b notes://in");
        assert_eq!(
            try_with("notes://in?code=ab&state=other"),
            "Failed(\"The answer does not belong to this sign-in\")"
        );
        assert_eq!(try_with("notes://in?error=server_error&error_description=Too+busy"), "Failed(\"Too busy\")");
        assert_eq!(try_with("notes://in?error=access_denied"), "Cancelled");
        assert_eq!(try_with(""), "Cancelled");
    }

    #[test]
    fn an_address_of_somebody_else_stays_as_it_is_and_so_does_the_answer() {
        let back = signal(String::new());
        let app = Headless::mount(move || {
            ux! {
                Button {
                    on_click: async move || back.set(match sign_in_at("https://id.test/sso?a=1", "app.test:/in").await {
                        Ok(address) => address,
                        Err(error) => format!("{error:?}"),
                    }),
                    "Go"
                }
            }
        });
        app.click("Go");
        assert!(app.native_calls()[0].contains("\"https://id.test/sso?a=1\""), "{:?}", app.native_calls());
        app.sign_in("app.test:/in?loginToken=7");
        assert_eq!(back.get(), "app.test:/in?loginToken=7");
        app.click("Go");
        app.sign_in("");
        assert_eq!(back.get(), "Cancelled");
    }

    #[test]
    fn tokens_are_exchanged_kept_and_renewed() {
        let shown = signal(None::<Tokens>);
        let app = Headless::mount(move || {
            let code = Code {
                code: "c/1".into(),
                verifier: "v".into(),
                redirect: "notes://in".into(),
                client_id: "me".into(),
            };
            const TOKENS: &str = "https://id.example.com/token";
            ux! {
                View {
                    Button { on_click: async move || shown.set(code.exchange(TOKENS).await.ok()), "Start" }
                    Button {
                        on_click: async move || {
                            if let Some(old) = shown.get() {
                                shown.set(old.renew(TOKENS, "me").await.ok());
                            }
                        },
                        "Renew"
                    }
                }
            }
        });
        app.click("Start");
        let answer = r#"{ "access_token": "one", "refresh_token": "more", "expires_in": 3600 }"#;
        app.respond("https://id.example.com/token", Ok((200, answer)));
        let first = shown.get().unwrap();
        assert!(first.access == "one" && first.is_fresh());
        assert_eq!(serde_json::from_str::<Tokens>(&serde_json::to_string(&first).unwrap()).unwrap(), first);
        app.click("Renew");
        app.respond("https://id.example.com/token", Ok((200, r#"{ "access_token": "two", "expires_in": "1" }"#)));
        let second = shown.get().unwrap();
        assert_eq!(
            (second.access.as_str(), second.refresh.as_deref(), second.is_fresh()),
            ("two", Some("more"), false)
        );
    }
}
