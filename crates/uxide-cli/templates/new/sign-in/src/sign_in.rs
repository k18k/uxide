use serde::{Deserialize, Serialize};
use uxide::prelude::*;

use crate::session::Session;

#[derive(Serialize)]
struct Credentials {
    email: String,
    password: String,
}

#[derive(Deserialize)]
struct Answer {
    token: String,
}

#[component]
pub fn SignIn() -> impl IntoView {
    let session = use_context::<Session>();
    let (email, password) = (signal(String::new()), signal(String::new()));
    let (busy, problem) = (signal(false), signal(String::new()));
    let is_ready = move || !busy.get() && !email.get().is_empty() && !password.get().is_empty();

    // The button and the return key do the same.
    let submit = move || {
        if !is_ready() {
            return;
        }
        busy.set(true);
        problem.set(String::new());
        spawn(async move {
            let credentials = Credentials { email: email.get(), password: password.get() };
            let answer = Request::post("/sign-in").json(&credentials).await;
            busy.set(false);
            match answer {
                Ok(answer) if answer.status == 401 => problem.set("This e-mail or password is wrong.".into()),
                Ok(answer) => match answer.json::<Answer>() {
                    Ok(answer) => session.sign_in(&answer.token),
                    Err(error) => problem.set(format!("The server gave an answer that makes no sense: {error}")),
                },
                Err(error) => problem.set(error),
            }
        });
    };

    ux! {
        ScrollView {
            padding: 24,
            padding_top: 96,
            gap: 16,
            max_width: 420,
            Text { font_size: 28, bold: true, "Welcome" }
            TextInput {
                value: email,
                placeholder: "E-mail",
                keyboard: Keyboard::Email,
                content: ContentType::Email,
            }
            TextInput {
                value: password,
                placeholder: "Password",
                secure: true,
                content: ContentType::Password,
                on_submit: submit,
            }
            if !problem.get().is_empty() {
                Text { color: Color::Danger, text: problem }
            }
            Button {
                on_click: submit,
                disabled: move || !is_ready(),
                text: move || if busy.get() { "One moment…" } else { "Sign in" }.to_string(),
            }
        }
    }
}
