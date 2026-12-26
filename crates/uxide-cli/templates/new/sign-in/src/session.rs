use uxide::clear_cache;
use uxide::prelude::*;

const TOKEN: &str = "session.token";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum State {
    /// The device is being asked for the token.
    Restoring,
    SignedOut,
    SignedIn,
}

/// Who is signed in. Screens get it with `use_context::<Session>()`.
#[derive(Clone, Copy)]
pub struct Session {
    state: Signal<State>,
}

impl Session {
    /// Looks for the token of the last time.
    pub fn restore() -> Session {
        let session = Session { state: signal(State::Restoring) };
        Secrets::get(TOKEN).then(move |token: Option<String>| match token {
            Some(token) => session.open(&token),
            None => session.state.set(State::SignedOut),
        });
        session
    }

    pub fn state(self) -> State {
        self.state.get()
    }

    /// Keeps the token and opens the app.
    pub fn sign_in(self, token: &str) {
        Secrets::set(TOKEN, token).run();
        self.open(token);
    }

    pub fn sign_out(self) {
        Secrets::remove(TOKEN).run();
        http::set_header("Authorization", None);
        // What the last user has loaded is not for the next one.
        clear_cache();
        self.state.set(State::SignedOut);
    }

    fn open(self, token: &str) {
        // Every request has it from now on.
        http::set_header("Authorization", Some(&format!("Bearer {token}")));
        self.state.set(State::SignedIn);
    }
}
