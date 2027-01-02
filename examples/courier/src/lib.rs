//! Courier: tries the API of a server. An app in a window, with areas that the user makes larger,
//! menus on the right button and keys for everything that happens often.

mod answer;
mod curl;
mod desk;
mod editor;
mod json;
mod model;
mod parts;
mod sidebar;

use answer::AnswerView;
use desk::Desk;
use editor::{Address, Editor};
use sidebar::Sidebar;
use uxide::prelude::*;

/// A size of an area that is the same after a restart.
fn kept_size(key: &'static str, usual: f64) -> Signal<f64> {
    let size = signal(storage::get_json(key).unwrap_or(usual));
    effect(move || storage::set_json(key, &size.get()));
    size
}

#[component]
pub fn App() -> impl IntoView {
    set_theme(
        Theme::new()
            .color(Color::Accent, 0x2563EB, 0x60A5FA)
            .custom("key", 0x1D4ED8, 0x93C5FD)
            .custom("text", 0x15803D, 0x86EFAC)
            .custom("number", 0xB45309, 0xFCD34D)
            .custom("word", 0x9333EA, 0xD8B4FE),
    );
    let desk = Desk::new();
    let (sidebar, editor) = (kept_size("sidebar", 270.0), kept_size("editor", 300.0));
    shortcut("Ctrl+Enter", "Send", move || desk.send());
    shortcut("Ctrl+S", "Save", move || desk.save());
    shortcut("Ctrl+N", "New request", move || desk.clear());

    ux! {
        Split {
            size: sidebar,
            min: 200,
            max: 460,
            grow: 1,
            Sidebar { desk }
            Split {
                size: editor,
                min: 170,
                max: 700,
                vertical: true,
                grow: 1,
                View { grow: 1, Address { desk } Editor { desk } }
                AnswerView { desk }
            }
        }
    }
}

#[uxide::main(gtk, windows, mac)]
fn start() {
    uxide::launch(App);
}

#[cfg(test)]
mod tests {
    use uxide::headless::Headless;

    use super::App;

    const URL: &str = "https://api.example.com/users";

    fn app() -> Headless {
        let app = Headless::mount(App);
        app.resize(1100, 760);
        app
    }

    #[test]
    fn a_request_is_sent_and_its_answer_is_shown() {
        let app = app();
        assert!(app.type_text("https://api.example.com/users", URL));
        assert!(app.type_text("Parameter", "page"));
        assert!(app.type_text("Value", "2"));
        app.press_key("Ctrl+Enter");
        let address = format!("{URL}?page=2");
        assert_eq!(app.pending_requests(), [address.as_str()]);
        assert!(app.respond(&address, Ok((200, r#"{"name":"Ada"}"#))));
        assert!(app.texts().contains(&"200 OK".to_string()), "{:?}", app.texts());
        assert!(app.texts().contains(&"{\n  \"name\": \"Ada\"\n}".to_string()), "{:?}", app.texts());
        assert!(app.errors().is_empty());
    }

    #[test]
    fn a_request_that_was_stopped_says_nothing_more() {
        let app = app();
        app.type_text("https://api.example.com/users", URL);
        app.click("Send");
        assert!(app.click("Stop"));
        app.respond(URL, Ok((200, "late")));
        assert!(!app.texts().contains(&"late".to_string()));
        assert!(app.buttons().contains(&"Send".to_string()));
    }

    #[test]
    fn what_was_saved_is_there_after_a_restart_without_its_token() {
        let app = app();
        app.type_text("https://api.example.com/users", URL);
        app.type_text("Name of this request", "All users");
        app.press_key("Ctrl+S");
        assert!(app.texts().contains(&"All users".to_string()));
        let kept = app.stored("saved").unwrap();
        assert!(kept.contains(URL) && !kept.contains("secret"), "{kept}");
        app.press_key("Ctrl+N");
        assert!(app.tap("All users"));
        app.press_key("Ctrl+Enter");
        assert_eq!(app.pending_requests(), [URL]);
    }

    #[test]
    fn a_missing_variable_is_named_before_anything_is_sent() {
        let app = app();
        app.type_text("https://api.example.com/users", "{{server}}/users");
        app.click("Send");
        assert!(app.texts().contains(&"There is no variable `server`.".to_string()));
        assert!(app.pending_requests().is_empty());
    }

    #[test]
    fn a_command_for_curl_becomes_a_request() {
        let app = app();
        assert!(app.click("From a curl command"));
        app.type_text("curl https://api.example.com/users", "curl -X DELETE https://a.b/1 -H 'X-Why: old'");
        assert!(app.click("Open"));
        assert_eq!(app.sheets(), 0);
        app.click("Send");
        let sent = app.sent_requests().pop().unwrap();
        assert_eq!((sent.method.as_str(), sent.url.as_str()), ("DELETE", "https://a.b/1"));
        assert_eq!(sent.header_value("X-Why"), Some("old"));
    }
}
