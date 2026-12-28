//! The request: its address above, and everything else on pages below it.

use uxide::prelude::*;

use crate::curl;
use crate::desk::Desk;
use crate::json;
use crate::model::{AuthKind, BodyKind, METHODS};
use crate::parts::{MONO, PairTable};

#[component]
pub fn Address(desk: Desk) -> impl IntoView {
    let copy = move || match desk.request() {
        Ok(request) => copy_to_clipboard(&curl::write(&request)),
        Err(error) => alert("Not copied", &error),
    };
    ux! {
        View {
            padding: 12,
            gap: 10,
            Row {
                gap: 8,
                align: Align::Center,
                View {
                    grow: 1,
                    TextInput {
                        value: desk.name,
                        placeholder: "Name of this request",
                        bare: true,
                        weight: Weight::Semibold,
                        font_size: 18,
                    }
                }
                Button { on_click: copy, "Copy as curl" }
                Button { on_click: move || desk.save(), "Save" }
            }
            Row {
                gap: 8,
                align: Align::Center,
                View {
                    width: 120,
                    Select {
                        value: desk.method,
                        options: METHODS.map(|method| (method.to_string(), method)),
                        label: "Method",
                    }
                }
                View {
                    grow: 1,
                    TextInput {
                        value: desk.url,
                        placeholder: "https://api.example.com/users",
                        keyboard: Keyboard::Url,
                        font: MONO,
                        autofocus: true,
                        on_submit: move || desk.send(),
                    }
                }
                if desk.is_waiting() {
                    Button { on_click: move || desk.stop(), "Stop" }
                } else {
                    Button { on_click: move || desk.send(), "Send" }
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Parameters,
    Headers,
    Authorization,
    Body,
}

#[component]
pub fn Editor(desk: Desk) -> impl IntoView {
    let page = signal(Page::Parameters);
    let count = |name: &str, pairs: crate::desk::Pairs| {
        let on = pairs.with(|pairs| pairs.iter().filter(|(_, pair)| pair.on && !pair.name.is_empty()).count());
        if on == 0 { name.to_string() } else { format!("{name} ({on})") }
    };
    let pages = move || {
        vec![
            (Page::Parameters, count("Parameters", desk.params)),
            (Page::Headers, count("Headers", desk.headers)),
            (Page::Authorization, "Authorization".to_string()),
            (Page::Body, "Body".to_string()),
        ]
    };
    ux! {
        View {
            grow: 1,
            View {
                padding_x: 12,
                padding_bottom: 8,
                Segments { value: page, options: pages, label: "Part of the request" }
            }
            ScrollView {
                grow: 1,
                padding_x: 12,
                padding_bottom: 12,
                match page.get() {
                    Page::Parameters => { PairTable { pairs: desk.params, name: "Parameter", value: "Value" } }
                    Page::Headers => { PairTable { pairs: desk.headers, name: "Header", value: "Value" } }
                    Page::Authorization => { Authorization { desk } }
                    Page::Body => { Body { desk } }
                }
            }
        }
    }
}

#[component]
fn Authorization(desk: Desk) -> impl IntoView {
    ux! {
        View {
            gap: 10,
            max_width: 520,
            Select {
                value: desk.auth,
                label: "Kind of authorization",
                options: [
                    (AuthKind::None, "None"),
                    (AuthKind::Bearer, "Bearer token"),
                    (AuthKind::Basic, "Name and password"),
                ],
            }
            match desk.auth.get() {
                AuthKind::None => {}
                AuthKind::Bearer => {
                    TextInput { value: desk.secret, placeholder: "Token", secure: true, plain: true }
                }
                AuthKind::Basic => {
                    TextInput { value: desk.user, placeholder: "Name", plain: true }
                    TextInput { value: desk.secret, placeholder: "Password", secure: true, plain: true }
                }
            }
            if desk.auth.get() != AuthKind::None {
                Text {
                    font_size: 13,
                    color: Color::SecondaryText,
                    "It is saved in the keyring of this computer and not with the request."
                }
            }
        }
    }
}

#[component]
fn Body(desk: Desk) -> impl IntoView {
    let tidy = move || match json::pretty(&desk.body.get_untracked()) {
        Some(pretty) => desk.body.set(pretty),
        None => alert("Not changed", "This is not valid JSON."),
    };
    ux! {
        View {
            gap: 10,
            Row {
                gap: 8,
                align: Align::Center,
                View {
                    width: 180,
                    Select {
                        value: desk.body_kind,
                        label: "Kind of body",
                        options: [
                            (BodyKind::None, "None"),
                            (BodyKind::Json, "JSON"),
                            (BodyKind::Form, "Form"),
                            (BodyKind::Text, "Text"),
                        ],
                    }
                }
                if desk.body_kind.get() == BodyKind::Json {
                    Button { on_click: tidy, "Tidy up" }
                }
            }
            if desk.body_kind.get() != BodyKind::None {
                TextInput { value: desk.body, multiline: true, plain: true, font: MONO, placeholder: "Body" }
            }
        }
    }
}
