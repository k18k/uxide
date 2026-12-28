//! What was saved and what was sent.

use uxide::prelude::*;

use crate::curl;
use crate::desk::{Desk, numbered, written};
use crate::model::Draft;
use crate::parts::{MONO, PairTable, method_color};

#[component]
pub fn Sidebar(desk: Desk) -> impl IntoView {
    let shows_past = signal(false);
    ux! {
        View {
            grow: 1,
            background: Color::Surface,
            Row {
                padding: 10,
                gap: 4,
                align: Align::Center,
                View { grow: 1, Text { bold: true, font_size: 18, "Courier" } }
                IconButton {
                    icon: icons::PLUS,
                    label: format!("New request ({})", shortcut_label("Ctrl+N")),
                    on_click: move || desk.clear(),
                }
                IconButton {
                    icon: icons::FILE,
                    label: "From a curl command",
                    on_click: move || sheet(move || ux! { FromCurl { desk } }),
                }
                IconButton {
                    icon: icons::SETTINGS,
                    label: "Variables",
                    on_click: move || sheet(move || ux! { Variables { desk } }),
                }
            }
            View {
                padding_x: 10,
                padding_bottom: 8,
                Segments { value: shows_past, options: [(false, "Saved"), (true, "History")], label: "What to list" }
            }
            ScrollView {
                grow: 1,
                padding_x: 6,
                gap: 2,
                if shows_past.get() {
                    if desk.past.with(Vec::is_empty) {
                        Hint { text: "Requests that you send are listed here." }
                    }
                    for past in desk.past.get() {
                        Entry {
                            draft: past.draft.clone(),
                            about: match past.status {
                                Some(status) => format!("{status} · {}", format::ago(past.at)),
                                None => format!("no answer · {}", format::ago(past.at)),
                            },
                            desk: desk,
                            can_delete: false,
                        }
                    }
                } else {
                    if desk.saved.with(Vec::is_empty) {
                        Hint { text: format!("Save a request with {} to keep it here.", shortcut_label("Ctrl+S")) }
                    }
                    for draft in desk.saved.get() {
                        Entry { draft: draft, about: String::new(), desk: desk, can_delete: true }
                    }
                }
            }
        }
    }
}

#[component]
fn Hint(text: String) -> impl IntoView {
    ux! { View { padding: 16, Text { color: Color::SecondaryText, align: Align::Center, "{text}" } } }
}

#[component]
fn Entry(draft: Draft, about: String, desk: Desk, can_delete: bool) -> impl IntoView {
    let has_about = !about.is_empty();
    let (id, title, method) = (draft.id, draft.title(), draft.method.clone());
    let is_open = move || can_delete && desk.id.get() == id;
    let copied = draft.clone();
    let copy = move || desk.open(Draft { id: 0, name: format!("{} (copy)", copied.title()), ..copied.clone() }, None);
    let mut menu = vec![MenuItem::new("Open a copy", copy)];
    if can_delete {
        let name = title.clone();
        let delete =
            move || confirm(&format!("Delete “{name}”?"), "This cannot be undone.", move || desk.delete(id));
        menu.push(MenuItem::new("Delete", delete).destructive());
    }
    ux! {
        Row {
            on_click: move || desk.open(draft.clone(), None),
            context_menu: menu,
            selected: is_open,
            padding_x: 10,
            padding_y: 7,
            gap: 8,
            corner_radius: 6,
            align: Align::Center,
            background: move || if is_open() { Color::Accent.alpha(0.16) } else { Color::Clear },
            Text { font: MONO, font_size: 12, bold: true, color: method_color(&method), "{method}" }
            View {
                grow: 1,
                Text { max_lines: 1, "{title}" }
                if has_about {
                    Text { font_size: 12, max_lines: 1, color: Color::SecondaryText, "{about}" }
                }
            }
        }
    }
}

#[component]
fn FromCurl(desk: Desk) -> impl IntoView {
    let (command, error) = (signal(String::new()), signal(false));
    let read = move || match curl::read(&command.get_untracked()) {
        Some((draft, secret)) => {
            desk.open(draft, Some(secret));
            dismiss();
        }
        None => error.set(true),
    };
    ux! {
        View {
            padding: 24,
            gap: 14,
            Text { bold: true, font_size: 20, "From a curl command" }
            TextInput {
                value: command,
                multiline: true,
                autofocus: true,
                plain: true,
                font: MONO,
                placeholder: "curl https://api.example.com/users",
            }
            if error.get() {
                Text { color: Color::Danger, "This is not a command for curl with an address in it." }
            }
            Row {
                gap: 8,
                justify: Justify::End,
                Button { on_click: dismiss, "Cancel" }
                Button { on_click: read, "Open" }
            }
        }
    }
}

#[component]
fn Variables(desk: Desk) -> impl IntoView {
    let pairs = signal(numbered(desk.variables.get_untracked()));
    effect(move || desk.variables.set(pairs.with(|pairs| written(pairs))));
    ux! {
        View {
            padding: 24,
            gap: 14,
            Text { bold: true, font_size: 20, "Variables" }
            Text {
                color: Color::SecondaryText,
                text: "Write {{name}} in an address, a header or a body, and the value takes its place.",
            }
            PairTable { pairs: pairs, name: "Name", value: "Value" }
            Row { justify: Justify::End, Button { on_click: dismiss, "Done" } }
        }
    }
}
