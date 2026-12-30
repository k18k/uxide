//! The keys of a real keyboard: in a browser, on a tablet, on a phone with one
//! connected.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use serde_json::{Value, json};

use crate::context::handler_with;
use crate::module::NativeCall;
use crate::platform::guard;
use crate::reactive::on_cleanup;
use crate::returns::{Here, here};

/// A key that was pressed. A key that is held down comes again and again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Key {
    /// What the key writes, with Shift `A` and without it `a`. Space is `' '`.
    Char(char),
    Enter,
    Backspace,
    Delete,
    Escape,
    Tab,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
}

const NAMES: [(&str, Key); 13] = [
    ("Enter", Key::Enter),
    ("Backspace", Key::Backspace),
    ("Delete", Key::Delete),
    ("Escape", Key::Escape),
    ("Tab", Key::Tab),
    ("Up", Key::Up),
    ("Down", Key::Down),
    ("Left", Key::Left),
    ("Right", Key::Right),
    ("Home", Key::Home),
    ("End", Key::End),
    ("PageUp", Key::PageUp),
    ("PageDown", Key::PageDown),
];

impl Key {
    /// A single letter, or one of the names above.
    fn from_name(name: &str) -> Option<Key> {
        let mut letters = name.chars();
        if let (Some(letter), None) = (letters.next(), letters.next()) {
            return Some(Key::Char(letter));
        }
        if name.eq_ignore_ascii_case("space") {
            return Some(Key::Char(' '));
        }
        NAMES.iter().find(|(own, _)| own.eq_ignore_ascii_case(name)).map(|(_, key)| *key)
    }

    fn name(self) -> String {
        match self {
            Key::Char(letter) => letter.to_string(),
            key => NAMES.iter().find(|(_, own)| *own == key).map_or(String::new(), |(name, _)| name.to_string()),
        }
    }
}

/// A key with those that are held down with it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Press {
    key: Key,
    /// ⌘ on devices from Apple.
    ctrl: bool,
    shift: bool,
    alt: bool,
}

impl Press {
    /// Reads `Ctrl+Shift+P`.
    fn parse(text: &str) -> Option<Press> {
        let (before, key) = match text.strip_suffix('+') {
            // The key itself is a plus.
            Some(before) if before.is_empty() || before.ends_with('+') => (before, "+"),
            _ => text.rsplit_once('+').unwrap_or(("", text)),
        };
        let mut press = Press { key: Key::from_name(key.trim())?, ctrl: false, shift: false, alt: false };
        for part in before.split('+').map(str::trim).filter(|part| !part.is_empty()) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "cmd" => press.ctrl = true,
                "shift" => press.shift = true,
                "alt" => press.alt = true,
                _ => return None,
            }
        }
        Some(press)
    }

    fn label(self, is_apple: bool) -> String {
        let key = match self.key {
            Key::Char(' ') => "Space".to_string(),
            Key::Char(letter) => letter.to_uppercase().to_string(),
            key => key.name(),
        };
        if !is_apple {
            let held = [(self.ctrl, "Ctrl+"), (self.shift, "Shift+"), (self.alt, "Alt+")];
            return held.iter().filter(|(held, _)| *held).map(|(_, name)| *name).collect::<String>() + &key;
        }
        let sign = match self.key {
            Key::Enter => "↩",
            Key::Backspace => "⌫",
            Key::Delete => "⌦",
            Key::Escape => "⎋",
            Key::Tab => "⇥",
            Key::Up => "↑",
            Key::Down => "↓",
            Key::Left => "←",
            Key::Right => "→",
            _ => &key,
        };
        // In the order of Apple's menus.
        let held = [(self.alt, "⌥"), (self.shift, "⇧"), (self.ctrl, "⌘")];
        held.iter().filter(|(held, _)| *held).map(|(_, name)| *name).collect::<String>() + sign
    }

    /// Whether the user has pressed what this one describes.
    fn is(self, pressed: Press) -> bool {
        let same_key = match (self.key, pressed.key) {
            (Key::Char(own), Key::Char(other)) => own.to_lowercase().eq(other.to_lowercase()),
            (own, other) => own == other,
        };
        // Some signs need Shift on one keyboard and not on another.
        let any_shift = matches!(self.key, Key::Char(letter) if !letter.is_alphabetic() && letter != ' ');
        same_key && self.ctrl == pressed.ctrl && self.alt == pressed.alt && (any_shift || self.shift == pressed.shift)
    }

    /// Whether it means something also while the user writes.
    fn is_for_fields(self) -> bool {
        self.ctrl || self.alt || self.key == Key::Escape
    }
}

/// What the function given to [`on_key`] returns: nothing, or whether it has used
/// the key.
pub trait KeyAnswer {
    #[doc(hidden)]
    fn has_used_it(self) -> bool;
}

impl KeyAnswer for () {
    fn has_used_it(self) -> bool {
        false
    }
}

impl KeyAnswer for bool {
    fn has_used_it(self) -> bool {
        self
    }
}

/// Gets a key, and notes whether it has used it.
type OnKey = Rc<dyn Fn((Key, Rc<Cell<bool>>))>;

#[derive(Clone)]
enum Wanted {
    Every(OnKey),
    Shortcut { press: Press, name: String, run: Rc<dyn Fn(())> },
}

struct Listener {
    id: u64,
    here: Rc<Here>,
    wanted: Wanted,
}

thread_local! {
    static LISTENERS: RefCell<Vec<Listener>> = const { RefCell::new(Vec::new()) };
    static NEXT: Cell<u64> = const { Cell::new(0) };
    static STARTED: Cell<bool> = const { Cell::new(false) };
}

fn listen(wanted: Wanted) {
    let id = NEXT.replace(NEXT.get() + 1);
    let is_shortcut = matches!(wanted, Wanted::Shortcut { .. });
    LISTENERS.with_borrow_mut(|all| all.push(Listener { id, here: Rc::new(here()), wanted }));
    on_cleanup(move || {
        let _ = LISTENERS.try_with(|all| all.borrow_mut().retain(|listener| listener.id != id));
        if is_shortcut {
            show();
        }
    });
    start();
    if is_shortcut {
        show();
    }
}

/// Calls the native half. In a test there is none, see `Headless::press_key`.
fn native(function: &'static str, arguments: &Value, events: bool, reply: impl Fn(&str) + 'static) {
    if cfg!(any(target_os = "ios", target_os = "android", target_arch = "wasm32")) {
        let _goes_on = crate::patches::inside::native_call(NativeCall {
            module: "Keys",
            swift: "UxideKeys",
            kotlin: "dev.uxide.Keys",
            js: "UxideKeys",
            function,
            arguments: arguments.to_string(),
            events,
            reply: Rc::new(reply),
        });
    }
}

fn start() {
    if STARTED.replace(true) {
        return;
    }
    #[cfg(all(uxide_desktop, any(target_os = "linux", target_os = "windows")))]
    crate::desktop::on_keys(|name, ctrl, shift, alt, in_field| {
        Key::from_name(name).is_some_and(|key| pressed(Press { key, ctrl, shift, alt }, in_field))
    });
    native("listen", &json!({}), true, |event| {
        let event: Value = serde_json::from_str(event).unwrap_or_default();
        let event = &event["Ok"];
        let held = |name: &str| event[name] == true;
        let Some(key) = event["key"].as_str().and_then(Key::from_name) else { return };
        let press = Press { key, ctrl: held("ctrl"), shift: held("shift"), alt: held("alt") };
        // The native half waits for this before it goes on.
        if pressed(press, held("field")) {
            native("taken", &json!({}), false, |_| {});
        }
    });
}

/// Tells the system the names of the shortcuts.
fn show() {
    let shortcuts: Vec<_> = LISTENERS.with_borrow(|all| {
        let shown = all.iter().filter_map(|listener| match &listener.wanted {
            Wanted::Shortcut { press, name, .. } => Some(json!({
                "key": press.key.name(), "ctrl": press.ctrl, "shift": press.shift, "alt": press.alt, "name": name,
            })),
            Wanted::Every(_) => None,
        });
        shown.collect()
    });
    native("show", &json!({ "shortcuts": shortcuts }), false, |_| {});
}

/// Hands a key to who wants it, the newest first. Returns whether it was used.
fn pressed(press: Press, in_field: bool) -> bool {
    let listeners: Vec<_> = LISTENERS.with_borrow(|all| {
        let visible = all.iter().rev().filter(|listener| listener.here.is_on_top());
        visible.map(|listener| listener.wanted.clone()).collect()
    });
    for wanted in &listeners {
        if let Wanted::Shortcut { press: own, run, .. } = wanted
            && own.is(press)
            && (!in_field || own.is_for_fields())
        {
            guard(|| run(()));
            return true;
        }
    }
    if in_field || press.ctrl || press.alt {
        return false;
    }
    listeners.iter().any(|wanted| {
        let Wanted::Every(run) = wanted else { return false };
        let used = Rc::new(Cell::new(false));
        guard(|| run((press.key, used.clone())));
        used.get()
    })
}

/// Whether somebody on top waits for these keys, so that they mean what the app says.
#[cfg(target_abi = "macabi")]
pub(crate) fn hears(text: &str) -> bool {
    let press = read(text);
    LISTENERS.with_borrow(|all| {
        all.iter().filter(|listener| listener.here.is_on_top()).any(|listener| match &listener.wanted {
            Wanted::Shortcut { press: own, .. } => own.is(press),
            Wanted::Every(_) => !press.ctrl && !press.alt,
        })
    })
}

/// For `Headless`: `text` as in [`shortcut`].
pub(crate) fn press(text: &str, in_field: bool) -> bool {
    pressed(read(text), in_field)
}

/// For tests on a device: the name of the key, and whether Ctrl, Shift and Alt
/// are held.
pub(crate) fn parts(text: &str) -> (String, bool, bool, bool) {
    let press = read(text);
    (press.key.name(), press.ctrl, press.shift, press.alt)
}

#[track_caller]
fn read(text: &str) -> Press {
    Press::parse(text).unwrap_or_else(|| {
        panic!("`{text}` is not a key: write a letter or a name such as `Escape`, with `Ctrl+`, `Shift+` or `Alt+` before it")
    })
}

/// Hears the keys of a real keyboard for as long as the component that calls it
/// is there: for a game, or arrows in a list.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Guess() -> impl IntoView {
///     let word = signal(String::new());
///     on_key(move |key| match key {
///         Key::Char(letter) if letter.is_alphabetic() => word.update(|word| word.push(letter)),
///         Key::Backspace => word.update(|word| { word.pop(); }),
///         _ => {}
///     });
///     ux! { Text { text: word } }
/// }
///
/// let app = uxide::headless::Headless::mount(Guess);
/// app.press_key("a");
/// app.press_key("b");
/// app.press_key("Backspace");
/// assert_eq!(app.texts(), ["a"]);
/// ```
///
/// It hears nothing while the user writes in a field, while another tab is
/// shown, and while a screen or a sheet lies over it. Keys together with Ctrl, ⌘
/// or Alt are for [`shortcut`].
///
/// The system still does with the key what it always does, such as scrolling with
/// the arrows. Return `true` from the function for a key that you have used, and
/// `false` for the others: then a used key goes no further.
#[track_caller]
pub fn on_key<R: KeyAnswer>(run: impl Fn(Key) -> R + 'static) {
    listen(Wanted::Every(Rc::new(handler_with("on_key", move |(key, used): (Key, Rc<Cell<bool>>)| {
        used.set(run(key).has_used_it());
    }))));
}

/// Runs something when the user presses keys together, for as long as the
/// component that calls it is there. `name` says what it does, for the list of
/// shortcuts that an iPad shows while ⌘ is held, and Android for Meta and `/`.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Editor() -> impl IntoView {
///     let (text, saved) = (signal(String::new()), signal(false));
///     shortcut("Ctrl+S", "Save", move || saved.set(true));
///     shortcut("Escape", "Close", || pop());
///     ux! {
///         View {
///             TextInput { value: text, label: "Note" }
///             if saved.get() { Text { "Saved" } }
///         }
///     }
/// }
///
/// let app = uxide::headless::Headless::mount(Editor);
/// app.press_key("Ctrl+S");
/// assert_eq!(app.texts().last().unwrap(), "Saved");
/// ```
///
/// `keys` is a letter, a sign or a name of [`Key`], with `Ctrl+`, `Shift+` and
/// `Alt+` before it. `Ctrl` is ⌘ on devices from Apple. With `Ctrl` or `Alt`, and for
/// `Escape`, it works also while the user writes in a field.
///
/// A shortcut on the screen on top wins over the same one below it. One of a
/// component around the `Stack` works on every screen, but not under a sheet.
/// Browsers keep a few for themselves, such as Ctrl+T, Ctrl+N and Ctrl+W.
///
/// # Panics
///
/// If `keys` cannot be read.
#[track_caller]
pub fn shortcut(keys: &str, name: impl Into<String>, run: impl Fn() + 'static) {
    let run = Rc::new(handler_with("shortcut", move |()| run()));
    listen(Wanted::Shortcut { press: read(keys), name: name.into(), run });
}

/// How the people who use this device write a shortcut: `⌘S` for `Ctrl+S` on devices from Apple,
/// `Ctrl+S` elsewhere. For a label or a hint in the app, with the same text as in [`shortcut`].
///
/// ```
/// use uxide::prelude::*;
///
/// assert_eq!(shortcut_label("Ctrl+Shift+S"), "Ctrl+Shift+S"); // ⇧⌘S on a Mac
/// ```
///
/// # Panics
///
/// If `keys` cannot be read.
#[track_caller]
pub fn shortcut_label(keys: &str) -> String {
    read(keys).label(is_apple())
}

/// Also a browser on a device from Apple, where the web half listens to ⌘.
fn is_apple() -> bool {
    #[cfg(all(target_arch = "wasm32", not(target_os = "wasi")))]
    {
        crate::web::is_apple()
    }
    #[cfg(not(all(target_arch = "wasm32", not(target_os = "wasi"))))]
    matches!(crate::release::platform_name(), "ios" | "mac")
}

#[cfg(test)]
mod tests {
    use super::{Key, Press};
    use crate::headless::Headless;
    use crate::prelude::*;

    #[test]
    fn shortcuts_are_read_as_people_write_them() {
        let press = |key, ctrl, shift, alt| Some(Press { key, ctrl, shift, alt });
        assert_eq!(Press::parse("Ctrl+S"), press(Key::Char('S'), true, false, false));
        assert_eq!(Press::parse("alt + shift + left"), press(Key::Left, false, true, true));
        assert_eq!(Press::parse("Ctrl++"), press(Key::Char('+'), true, false, false));
        assert_eq!(Press::parse("+"), press(Key::Char('+'), false, false, false));
        assert_eq!(Press::parse("Space"), press(Key::Char(' '), false, false, false));
        assert_eq!(Press::parse("Strg+S"), None);
        assert_eq!(Press::parse("Ctrl+"), None);
        assert!(Press::parse("Ctrl+s").unwrap().is(Press::parse("Ctrl+S").unwrap()));
        assert!(!Press::parse("S").unwrap().is(Press::parse("Shift+S").unwrap()));
        assert!(Press::parse("?").unwrap().is(Press::parse("Shift+?").unwrap()));
    }

    #[test]
    fn a_label_is_written_as_on_the_keyboard_of_the_user() {
        let label = |keys, is_apple| Press::parse(keys).unwrap().label(is_apple);
        assert_eq!(label("ctrl+s", true), "⌘S");
        assert_eq!(label("Ctrl+Shift+Alt+Left", true), "⌥⇧⌘←");
        assert_eq!(label("Ctrl+Enter", true), "⌘↩");
        assert_eq!(label("alt+ctrl+s", false), "Ctrl+Alt+S");
        assert_eq!(label("space", false), "Space");
    }

    /// Notes every key under a name.
    fn note(log: Signal<Vec<String>>, name: &'static str) {
        on_key(move |key| log.update(|log| log.push(format!("{name} {key:?}"))));
    }

    fn taken(log: Signal<Vec<String>>) -> Vec<String> {
        let all = log.get();
        log.set(Vec::new());
        all
    }

    #[test]
    fn only_what_is_on_top_hears_a_key() {
        let log = signal(Vec::new());
        let app = Headless::mount(move || {
            note(log, "app");
            ux! {
                Stack {
                    title: "Home",
                    { note(log, "home"); "" }
                    Button {
                        on_click: move || push("Next", move || { note(log, "next"); "" }),
                        "Next"
                    }
                }
            }
        });
        app.press_key("a");
        assert_eq!(taken(log), ["home Char('a')", "app Char('a')"]);
        app.click("Next");
        app.press_key("Enter");
        assert_eq!(taken(log), ["next Enter", "app Enter"]);
        sheet(move || {
            note(log, "sheet");
            ""
        });
        app.press_key("Up");
        assert_eq!(taken(log), ["sheet Up"]);
        dismiss();
        app.back();
        app.press_key("Down");
        assert_eq!(taken(log), ["home Down", "app Down"]);
    }

    #[test]
    fn a_tab_that_is_not_shown_hears_nothing() {
        let log = signal(Vec::new());
        let app = Headless::mount(move || {
            ux! {
                Tabs {
                    Tab { title: "One", Stack { title: "One", { note(log, "one"); "" } } }
                    Tab {
                        title: "Two",
                        Stack {
                            title: "Two",
                            { note(log, "two"); "" }
                            Button { on_click: move || push("In", move || { note(log, "in"); "" }), "In" }
                        }
                    }
                }
            }
        });
        app.press_key("a");
        app.select_tab("Two");
        app.press_key("b");
        app.click("In");
        app.press_key("c");
        app.select_tab("One");
        app.press_key("d");
        assert_eq!(log.get(), ["one Char('a')", "two Char('b')", "in Char('c')", "one Char('d')"]);
    }

    #[test]
    fn a_lock_over_the_app_keeps_the_keys_from_it() {
        let (log, locked) = (signal(Vec::new()), signal(true));
        let app = Headless::mount(move || {
            note(log, "app");
            cover(locked, move || {
                note(log, "lock");
                ""
            });
            ""
        });
        app.press_key("1");
        locked.set(false);
        app.press_key("2");
        assert_eq!(log.get(), ["lock Char('1')", "app Char('2')"]);
    }

    #[test]
    fn a_used_key_goes_no_further() {
        let log = signal(Vec::new());
        let app = Headless::mount(move || {
            note(log, "first");
            on_key(|key| key == Key::Up);
            ""
        });
        assert!(app.press_key("Up"));
        assert!(!app.press_key("Down"));
        assert_eq!(log.get(), ["first Down"]);
    }

    #[test]
    fn a_shortcut_works_while_the_user_writes_and_a_letter_does_not() {
        let log = signal(Vec::new());
        let app = Headless::mount(move || {
            let (text, field) = (signal(String::new()), focus_handle());
            shortcut("Ctrl+S", "Save", move || log.update(|log| log.push("save".to_string())));
            shortcut("N", "New", move || log.update(|log| log.push("new".to_string())));
            note(log, "key");
            ux! {
                View {
                    TextInput { value: text, label: "Note", focus: field }
                    Button { on_click: move || field.take(), "Write" }
                }
            }
        });
        app.press_key("n");
        app.click("Write");
        app.press_key("n");
        app.press_key("a");
        app.press_key("Ctrl+S");
        assert_eq!(log.get(), ["new", "save"]);
    }
}
