//! Signing in, and an area that is open only after it.

use uxide::prelude::*;

mod account;
mod session;
mod sign_in;

use account::Account;
use session::{Session, State};
use sign_in::SignIn;

#[component]
fn App() -> impl IntoView {
    let session = Session::restore();
    provide_context(session);
    // Nobody sees the form for a moment who is signed in already.
    keep_splash_while(move || session.state() == State::Restoring);
    ux! {
        match session.state() {
            State::Restoring => { View { grow: 1 } }
            State::SignedOut => { SignIn {} }
            State::SignedIn => {
                Tabs {
                    Tab { title: "Home", icon: icons::HOME, Stack { title: "{{name}}", Home {} } }
                    Tab { title: "Account", icon: icons::USER, Stack { title: "Account", Account {} } }
                }
            }
        }
    }
}

#[component]
fn Home() -> impl IntoView {
    ux! {
        View {
            padding: 24,
            Text { "Only people who are signed in see this." }
        }
    }
}

#[uxide::main(ios, android, web)]
fn main() {
    // The address is under [values] in uxide.toml. For a server on your own
    // computer: uxide run web --env API_URL=http://localhost:8080
    http::set_base_url(&env("API_URL").unwrap_or(app_value!("server").into()));
    uxide::launch(App);
}

#[cfg(test)]
mod tests {
    use uxide::headless::Headless;

    use super::App;

    fn sign_in() -> Headless {
        let app = Headless::mount(App);
        app.reply_native("Secrets.get", None::<String>);
        app.type_text("E-mail", "ada@example.com");
        app.type_text("Password", "a good one");
        app.click("Sign in");
        app
    }

    #[test]
    fn the_token_opens_the_app_and_is_kept() {
        let app = sign_in();
        app.respond("/sign-in", Ok((200, r#"{ "token": "abc" }"#)));
        assert_eq!(app.tabs(), ["Home", "Account"]);
        assert!(app.native_calls().last().is_some_and(|call| call.starts_with("Secrets.set(")));
    }

    #[test]
    fn a_wrong_password_is_said() {
        let app = sign_in();
        app.respond("/sign-in", Ok((401, "")));
        assert!(app.texts().contains(&"This e-mail or password is wrong.".to_string()));
    }

    #[test]
    fn who_was_signed_in_still_is() {
        let app = Headless::mount(App);
        app.reply_native("Secrets.get", Some("abc"));
        assert_eq!(app.tabs(), ["Home", "Account"]);
    }
}
