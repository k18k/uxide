//! Folio: writes notes in Markdown. The notes are ordinary files in a folder of the user, so
//! another program can change them at any time.

mod markdown;
mod preview;
mod shelf;

use preview::Preview;
use shelf::Shelf;
use uxide::focus_handle;
use uxide::prelude::*;

#[component]
pub fn App() -> impl IntoView {
    set_theme(Theme::new().color(Color::Accent, 0x7C3AED, 0xA78BFA));
    let shelf = Shelf::new();
    let shows_preview = signal(true);
    let search = focus_handle();

    window_title(move || match shelf.open.get() {
        Some(name) if shelf.is_changed() => format!("• {name} – Folio"),
        Some(name) => format!("{name} – Folio"),
        None => "Folio".to_string(),
    });
    // The last letters are not on the disk yet.
    before_close(move || {
        let is_saved = !uxide::untrack(|| shelf.is_changed());
        if !is_saved && shelf.conflict.with_untracked(Option::is_some) {
            confirm("Close without your changes?", "Another program has changed this note too.", close_window);
        } else if !is_saved {
            shelf.save(close_window);
        }
        is_saved
    });
    // A phone may end an app that nobody looks at, without a question.
    effect(move || {
        if app_state() != AppState::Active {
            shelf.save_changes();
        }
    });
    // Beside the text where there is room for both. A phone shows one of them, first the text.
    effect(move || shows_preview.set(wide()));
    shortcut("Ctrl+N", "New note", move || shelf.create());
    shortcut("Ctrl+S", "Save", move || shelf.save(|| {}));
    shortcut("Ctrl+F", "Search", move || search.take());
    shortcut("Ctrl+P", "Preview", move || shows_preview.update(|shows| *shows = !*shows));

    ux! {
        if let Some(folder) = shelf.folder.get() {
            Open { folder: folder, shelf: shelf, shows_preview: shows_preview, search: search }
        } else {
            Welcome { shelf }
        }
    }
}

#[component]
fn Welcome(shelf: Shelf) -> impl IntoView {
    ux! {
        View {
            grow: 1,
            gap: 12,
            align: Align::Center,
            justify: Justify::Center,
            Icon { path: icons::EDIT, size: 40, color: Color::Accent }
            Text { bold: true, font_size: 24, "Folio" }
            Text { color: Color::SecondaryText, "Choose a folder. Every Markdown file in it is a note." }
            Button { on_click: async move || shelf.choose_folder().await, "Choose a folder" }
        }
    }
}

/// The folder: with everything beside each other, or on a phone one screen over another.
#[component]
fn Open(folder: UserFolder, shelf: Shelf, shows_preview: Signal<bool>, search: uxide::Focus) -> impl IntoView {
    shelf.look();
    Folders::changes(folder.clone()).each(move |()| shelf.look());
    let name = stored(folder.name());
    ux! {
        if wide() {
            Desk { name: name.get(), shelf: shelf, shows_preview: shows_preview, search: search }
        } else {
            Stack {
                title: name.get(),
                Notes { name: name.get(), shelf: shelf, shows_preview: shows_preview, search: search }
            }
        }
    }
}

/// The notes and the open one beside each other.
#[component]
fn Desk(name: String, shelf: Shelf, shows_preview: Signal<bool>, search: uxide::Focus) -> impl IntoView {
    let list = signal(250.0);
    ux! {
        Split {
            size: list,
            min: 180,
            max: 420,
            grow: 1,
            Notes { name: name, shelf: shelf, shows_preview: shows_preview, search: search }
            Note { shelf: shelf, shows_preview: shows_preview }
        }
    }
}

/// A name with its key, which only a computer is sure to have.
fn with_key(name: &str, keys: &str) -> String {
    if uxide::untrack(wide) { format!("{name} ({})", shortcut_label(keys)) } else { name.to_string() }
}

/// Every note in the folder.
#[component]
fn Notes(name: String, shelf: Shelf, shows_preview: Signal<bool>, search: uxide::Focus) -> impl IntoView {
    // Without space beside the list, a note is a screen over it.
    let open = move || {
        if !uxide::untrack(wide) {
            push("", move || ux! { Note { shelf: shelf, shows_preview: shows_preview } });
        }
    };
    let create = move || {
        shelf.create();
        open();
    };
    ux! {
        View {
            grow: 1,
            background: move || if wide() { Color::Surface } else { Color::Background },
            Row {
                padding: 10,
                align: Align::Center,
                View { grow: 1, if wide() { Text { bold: true, max_lines: 1, "{name}" } } }
                IconButton { icon: icons::PLUS, label: with_key("New note", "Ctrl+N"), on_click: create }
                IconButton {
                    icon: icons::MORE,
                    label: "More",
                    menu: [MenuItem::new("Another folder…", move || spawn(shelf.choose_folder()))],
                }
            }
            View {
                padding_x: 10,
                padding_bottom: 8,
                TextInput {
                    value: shelf.search,
                    focus: search,
                    placeholder: with_key("Search", "Ctrl+F"),
                    plain: true,
                }
            }
            ScrollView {
                grow: 1,
                padding_x: 6,
                gap: 2,
                Problem { shelf }
                if shelf.found_notes().is_empty() {
                    View {
                        padding: 16,
                        Text {
                            color: Color::SecondaryText,
                            align: Align::Center,
                            text: move || {
                                if shelf.search.with(String::is_empty) { "No notes yet" } else { "Nothing found" }
                            },
                        }
                    }
                }
                for name in shelf.found_notes() {
                    key: name.clone(),
                    Entry { name: name, shelf: shelf, on_open: open }
                }
            }
        }
    }
}

/// What went wrong last.
#[component]
fn Problem(shelf: Shelf) -> impl IntoView {
    ux! {
        if let Some(error) = shelf.error.get() {
            View {
                padding: 10,
                background: Color::Danger.alpha(0.12),
                Text { color: Color::Danger, selectable: true, "{error}" }
            }
        }
    }
}

/// The open note.
#[component]
fn Note(shelf: Shelf, shows_preview: Signal<bool>) -> impl IntoView {
    let editor = signal(400.0);
    ux! {
        View {
            grow: 1,
            Problem { shelf }
            if let Some(name) = shelf.open.get() {
                if shelf.conflict.with(Option::is_some) {
                    Conflict { shelf }
                }
                Bar { name: name, shelf: shelf, shows_preview: shows_preview }
                if shows_preview.get() && wide() {
                    Split { size: editor, min: 200, grow: 1, Editor { shelf } Preview { text: shelf.text } }
                } else if shows_preview.get() {
                    Preview { text: shelf.text }
                } else {
                    Editor { shelf }
                }
            } else {
                View {
                    grow: 1,
                    align: Align::Center,
                    justify: Justify::Center,
                    Text {
                        color: Color::SecondaryText,
                        text: format!("Choose a note, or write a new one with {}.", shortcut_label("Ctrl+N")),
                    }
                }
            }
        }
    }
}

/// Phones have no trash for the files of a user.
const TRASH: &str = if cfg!(any(target_os = "android", all(target_os = "ios", not(target_abi = "macabi")))) {
    "This cannot be undone."
} else {
    "It goes into the trash."
};

#[component]
fn Entry(name: String, shelf: Shelf, on_open: Handler) -> impl IntoView {
    let own = stored(name.clone());
    let is_open = move || shelf.open.with(|open| open.as_ref() == Some(&own.get()));
    let remove = move || {
        let name = own.get();
        confirm(&format!("Delete “{name}”?"), TRASH, move || shelf.remove(name));
    };
    ux! {
        View {
            on_click: move || {
                shelf.show(own.get());
                on_open.run();
            },
            context_menu: [MenuItem::new("Delete", remove).destructive()],
            selected: is_open,
            padding_x: 10,
            padding_y: 7,
            corner_radius: 6,
            background: move || if is_open() { Color::Accent.alpha(0.16) } else { Color::Clear },
            Text { max_lines: 1, weight: Weight::Medium, "{name}" }
            Text {
                max_lines: 1,
                font_size: 13,
                color: Color::SecondaryText,
                text: move || own.with(|name| shelf.beginning(name)),
            }
        }
    }
}

#[component]
fn Conflict(shelf: Shelf) -> impl IntoView {
    ux! {
        Row {
            padding: 10,
            gap: 8,
            align: Align::Center,
            background: Color::Warning.alpha(0.16),
            View { grow: 1, Text { "Another program has changed this note." } }
            Button { on_click: move || shelf.decide(true), "Take that one" }
            Button { on_click: move || shelf.decide(false), "Keep mine" }
        }
    }
}

#[component]
fn Bar(name: String, shelf: Shelf, shows_preview: Signal<bool>) -> impl IntoView {
    let title = signal(name.clone());
    let (own, asked) = (stored(name.clone()), signal(name));
    // Enter asks for it, and then the field loses the focus and would ask again.
    let rename = move || {
        let wanted = title.get_untracked();
        if asked.get_untracked() != wanted {
            asked.set(wanted.clone());
            shelf.rename(own.get(), wanted);
        }
    };
    let count = move || {
        let words = shelf.text.with(|text| markdown::words(text));
        if words == 1 { "1 word".to_string() } else { format!("{} words", format::number(words as u32)) }
    };
    ux! {
        Row {
            padding_x: 14,
            padding_y: 8,
            gap: 10,
            align: Align::Center,
            View {
                grow: 1,
                TextInput {
                    value: title,
                    label: "Name of the note",
                    bare: true,
                    plain: true,
                    font_size: 20,
                    weight: Weight::Semibold,
                    on_submit: rename,
                    on_blur: rename,
                }
            }
            Text {
                font_size: 13,
                color: Color::SecondaryText,
                text: move || if shelf.is_changed() { "Not saved yet" } else { "Saved" },
            }
            Text { font_size: 13, color: Color::SecondaryText, text: count }
            IconButton {
                icon: icons::EYE,
                label: with_key("Preview", "Ctrl+P"),
                color: move || if shows_preview.get() { Color::Accent } else { Color::SecondaryText },
                on_click: move || shows_preview.update(|shows| *shows = !*shows),
            }
        }
    }
}

#[component]
fn Editor(shelf: Shelf) -> impl IntoView {
    ux! {
        View {
            grow: 1,
            padding_x: 14,
            TextInput {
                value: shelf.text,
                multiline: true,
                bare: true,
                grow: 1,
                autofocus: true,
                font: "monospace",
                placeholder: "Write here",
            }
        }
    }
}

#[uxide::main(ios, android, gtk, windows, mac)]
fn start() {
    uxide::launch(App);
}

#[cfg(test)]
mod tests {
    use uxide::headless::Headless;
    use uxide::prelude::*;

    use super::App;

    /// An app with one note in its folder.
    fn app() -> Headless {
        let app = Headless::mount(App);
        app.resize(1100, 760);
        app.click("Choose a folder");
        assert!(app.reply_native("Folders.pick", UserFolder::from_url("file:///home/ada/Notes")));
        let file = FolderFile { name: "Milk.md".into(), size: 4, changed: 1.0 };
        assert!(app.reply_native("Folders.files", vec![file]));
        assert!(app.reply_native("Folders.read", Bytes::from("# Buy".as_bytes())));
        app
    }

    #[test]
    fn a_note_is_saved_a_moment_after_the_last_letter() {
        let app = app();
        assert!(app.tap("Milk"));
        assert_eq!(app.window_title().as_deref(), Some("Milk – Folio"));
        app.type_text("Write here", "# Buy **two**");
        assert_eq!(app.window_title().as_deref(), Some("• Milk – Folio"));
        assert!(app.texts().contains(&"Buy two".to_string()), "the preview follows: {:?}", app.texts());
        app.advance(1_000);
        assert!(app.native_calls().last().is_some_and(|call| call.starts_with("Folders.write")));
        assert!(app.reply_native("Folders.write", ()));
        assert_eq!(app.window_title().as_deref(), Some("Milk – Folio"));
        assert!(app.errors().is_empty());
    }

    #[test]
    fn closing_waits_for_what_is_not_saved_yet() {
        let app = app();
        app.tap("Milk");
        assert!(app.try_to_close());
        app.type_text("Write here", "last words");
        assert!(!app.try_to_close());
        assert!(app.reply_native("Folders.write", ()));
        assert!(app.try_to_close());
    }

    #[test]
    fn a_change_from_outside_does_not_overwrite_what_was_typed() {
        let app = app();
        app.tap("Milk");
        app.type_text("Write here", "mine");
        assert!(app.reply_native("Folders.changes", ()));
        let file = FolderFile { name: "Milk.md".into(), size: 6, changed: 2.0 };
        app.reply_native("Folders.files", vec![file]);
        app.reply_native("Folders.read", Bytes::from("theirs".as_bytes()));
        assert!(app.texts().contains(&"Another program has changed this note.".to_string()), "{:?}", app.texts());
        assert!(app.click("Take that one"));
        assert!(app.texts().contains(&"theirs".to_string()), "{:?}", app.texts());
    }

    #[test]
    fn a_note_gets_its_new_name_once() {
        let app = app();
        app.tap("Milk");
        app.type_text("Name of the note", "Bread");
        app.submit("Name of the note");
        assert!(app.reply_native("Folders.rename", ()));
        assert_eq!(app.window_title().as_deref(), Some("Bread – Folio"));
        let renames = app.native_calls().iter().filter(|call| call.starts_with("Folders.rename")).count();
        assert_eq!(renames, 1);
        assert!(!app.texts().contains(&"Milk".to_string()), "{:?}", app.texts());
    }

    #[test]
    fn a_phone_shows_a_note_on_a_screen_of_its_own() {
        let app = app();
        app.resize(390, 844);
        assert!(app.texts().contains(&"Milk".to_string()));
        assert!(app.tap("Milk"));
        assert_eq!(app.pushed_titles(), [""]);
        app.type_text("Write here", "# Bread");
        assert!(!app.texts().contains(&"Bread".to_string()), "only the text at first: {:?}", app.texts());
        assert!(app.click("Preview"));
        assert!(app.texts().contains(&"Bread".to_string()), "{:?}", app.texts());
    }

    #[test]
    fn the_search_looks_into_the_notes() {
        let app = app();
        app.type_text("Search (Ctrl+F)", "buy");
        assert!(app.texts().contains(&"Milk".to_string()));
        app.type_text("Search (Ctrl+F)", "bread");
        assert!(app.texts().contains(&"Nothing found".to_string()));
    }
}
