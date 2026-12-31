# Signing in

This page shows how people sign in with an account they have somewhere else, such as Google or Apple, and where your app keeps the tokens. Since 0.2.

`sign_in` lets the user sign in at any provider that speaks OAuth 2 or OpenID Connect: Google, GitHub, Microsoft, Auth0, Keycloak or your own. The page opens in the browser of the system, where the user may be signed in already, and where your app cannot see their password.

```rust
use uxide::prelude::*;
use uxide::sign_in::SignInError;

const TOKENS: &str = "https://id.example.com/token";

fn provider() -> OAuth {
    OAuth::new("https://id.example.com/authorize", "notes-app").redirect("notes://signed-in").scopes(["openid", "profile"])
}

#[component]
fn Welcome(status: Signal<String>) -> impl IntoView {
    ux! {
        Button {
            on_click: async move || {
                let code = match sign_in(provider()).await {
                    Ok(code) => code,
                    Err(SignInError::Cancelled) => return, // the user closed the page
                    Err(SignInError::Failed(reason)) => return status.set(reason),
                };
                match code.exchange(TOKENS).await {
                    Ok(tokens) => {
                        Secrets::set("session", serde_json::to_string(&tokens).unwrap_or_default()).await;
                        status.set("Welcome".to_string());
                    }
                    Err(reason) => status.set(reason),
                }
            },
            "Sign in"
        }
    }
}

let status = signal(String::new());
let app = uxide::headless::Headless::mount(move || ux! { Welcome { status: status } });
app.click("Sign in");
app.sign_in("notes://signed-in?code=abc"); // where the page of the provider ends
app.respond(TOKENS, Ok((200, r#"{ "access_token": "secret", "expires_in": 3600 }"#)));
app.reply_native("Secrets.set", ());
assert_eq!(status.get(), "Welcome");
```

Uxide makes the state and the proof that this app started the sign-in (PKCE), and refuses an answer that does not fit. You need no secret in the app, and must not put one there.

This has been tried with a provider made for tests, not yet with the real Apple and Google ([#156](https://github.com/k18k/uxide/issues/156)).

## What the provider has to know

Enter these addresses where the provider asks for "redirect URIs":

| | |
|---|---|
| iOS | What you give to `redirect`, such as `notes://signed-in`. Nothing else to set up. |
| Android | The same, and `scheme = "notes"` under `[app]` in `uxide.toml`, or the browser cannot come back to the app |
| Web | The address of the app itself, such as `https://notes.example.com/`. While you develop that is `http://localhost:9000/`. |

Another app can claim the same scheme. The proof makes a stolen code useless, but a provider may want a real address, such as `https://notes.example.com/signed-in`. That works on phones once it is one of the `domains` of [links that open the app](navigation.md); on iOS also list the domain as `webcredentials`, in the file on your server and with `"com.apple.developer.associated-domains" = ["applinks:notes.example.com", "webcredentials:notes.example.com"]` under `[ios.entitlements]`. This way has not been tried yet.

In a browser the page is a popup, which opens only when `sign_in` is called from a tap. A provider answers a page of yours only if it allows it (CORS); if not, let your server do the exchange.

## An address that somebody else has made

Some libraries speak OAuth themselves, and some ways to sign in are not OAuth at all. `sign_in_at` opens any address in the same window and gives back the one that the page went to in the end. It adds and checks nothing: that is up to the library. Since the next version.

```rust
use uxide::prelude::*;

async fn enter(address: String) -> Result<String, String> {
    Ok(sign_in_at(address, "notes://signed-in").await?)
}
```

The address has to name the same `redirect`. In a browser that is the address of the app itself, and on a computer one with a fixed port. In a test `app.sign_in("notes://signed-in?token=abc")` ends it.

## With a server of your own

If you have one, do not call `exchange`. Send `code.code`, `code.verifier` and `code.redirect` to it. The server exchanges them, with the secret that the provider gave you, and answers with a session of its own.

## Where the tokens go

Into [`Secrets`](files.md#secrets), never into `storage`. An access token ends after minutes or hours; with `renew` the app gets a new one without the user:

```rust
use uxide::prelude::*;
use uxide::sign_in::Tokens;

/// The token for the next request, or `None` if the user has to sign in.
async fn token() -> Option<String> {
    let kept = Secrets::get("session").await?;
    let mut tokens: Tokens = serde_json::from_str(&kept).ok()?;
    if !tokens.is_fresh() {
        tokens = tokens.renew("https://id.example.com/token", "notes-app").await.ok()?;
        // Many providers take a refresh token only once, so keep the new one.
        Secrets::set("session", serde_json::to_string(&tokens).ok()?).await;
    }
    Some(tokens.access)
}

async fn load_notes(notes: Signal<Vec<String>>) -> Result<(), String> {
    let token = token().await.ok_or("Sign in first")?;
    let request = Request::get("https://api.example.com/notes").header("Authorization", &format!("Bearer {token}"));
    notes.set(request.fetch().await?);
    Ok(())
}
```

- Without a connection `renew` fails too. Tell that apart from a refusal before you ask somebody to sign in again.
- If several requests can find an old token at the same moment, renew it in one place, or the provider may take the second one for a thief.
- To sign out, call `Secrets::remove("session")` and [`uxide::clear_cache()`](data.md), and tell the provider if it has an address for that.
- `tokens.id` says who the user is. The app may show the name in it; what it allows somebody to do has to be decided by a server that checks it.

## Another account

The provider often remembers the user and signs them in at once. Many let them choose with `.parameter("prompt", "select_account")`. On iOS `.fresh(true)` opens a page that remembers nobody, and iOS then leaves out its question before.

## Google

Google works with `sign_in`, with `https://accounts.google.com/o/oauth2/v2/auth` and `https://oauth2.googleapis.com/token`. It wants a client id for each platform, so choose it with `cfg!(target_os = "ios")`:

- **iOS:** the redirect is the id backwards, such as `com.googleusercontent.apps.123-abc:/signed-in`.
- **Android:** the redirect is the id of the app, `com.example.notes:/signed-in`, with `scheme = "com.example.notes"`. Google switches this off for new clients: allow the "custom URI scheme" in the advanced settings of the client. Google recommends its own sheet instead, which needs its library and a [native module](modules.md) of yours.
- **Web:** Google wants a secret for the exchange, so that needs a server.

## Sign in with Apple

Apple [wants a login that keeps the user's data private](https://developer.apple.com/app-store/review/guidelines/#login-services), such as its own, in apps that offer signing in with Google, Facebook and the like. `AppleSignIn` shows the window of iOS:

```rust
use uxide::prelude::*;
use uxide::sign_in::AppleSignIn;

async fn with_apple(nonce: String, status: Signal<String>) {
    match AppleSignIn::ask(nonce).or(|| Ok(None)).await {
        Ok(Some(user)) => status.set(user.user), // send `user.identity_token` to your server
        Ok(None) => {}                            // closed, or not on iOS
        Err(reason) => status.set(reason),
    }
}
```

```toml
[ios]
team = "ABCDE12345"

[ios.entitlements]
"com.apple.developer.applesignin" = ["Default"]
```

- The `nonce` is a text that your server made up for this one time. The server looks for it in the `identity_token`, whose signature it checks with [the keys of Apple](https://appleid.apple.com/auth/keys).
- Name and address come **only the first time**, so save them at once.
- Show the button only on iOS, with `if cfg!(target_os = "ios")`, and follow Apple's [rules for its look](https://developer.apple.com/design/human-interface-guidelines/sign-in-with-apple). On Android and the web, Apple works through its web page and a server of yours.
- An app with accounts must also let users delete theirs.
