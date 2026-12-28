//! The counter of docs/src/contributing/architecture.md in a real window, for `xvfb-run` or a
//! desktop: `scripts/desktop.sh` runs it. With `-- --show` the window stays, to try it by hand.
//!
//! Not a normal test, because GTK wants the main thread and `cargo test` gives a test another.

#[cfg(not(all(uxide_desktop, target_os = "linux")))]
fn main() {}

#[cfg(all(uxide_desktop, target_os = "linux"))]
fn main() -> uxide::linux::gtk4::glib::ExitCode {
    app::run()
}

#[cfg(all(uxide_desktop, target_os = "linux"))]
mod app {
    use std::cell::Cell;
    use std::thread::ThreadId;
    use std::time::Duration;

    use uxide::linux::gtk4;
    use uxide::prelude::*;

    use gtk4::glib::{self, object::Cast};
    use gtk4::prelude::{ButtonExt, GtkWindowExt, WidgetExt};

    thread_local! {
        static ALL_CHECKED: Cell<bool> = const { Cell::new(false) };
        static HANDLED_ON: Cell<Option<ThreadId>> = const { Cell::new(None) };
    }

    #[component]
    fn Counter() -> impl IntoView {
        let count = signal(0);
        let sum = signal(0);
        ux! {
            View {
                padding: 24,
                gap: 12,
                Text { font_size: 24, "Count: {count}" }
                Button {
                    on_click: move || {
                        HANDLED_ON.set(Some(std::thread::current().id()));
                        count.update(|n| *n += 1);
                    },
                    "Add one"
                }
                Button { disabled: move || count.get() < 2, on_click: move || count.set(0), "Start again" }
                Button { on_click: || panic!("a mistake in the app"), "Fail" }
                Button { on_click: || copy_to_clipboard("text"), "Copy" }
                Button {
                    on_click: async move || {
                        let main = std::thread::current().id();
                        let there = background(|| std::thread::current().id()).await;
                        assert_ne!(there, main);
                        assert_eq!(std::thread::current().id(), main);
                        sum.set(1);
                    },
                    "Compute"
                }
                Text { "Computed: {sum}" }
                Row { Text { "Beside" } }
            }
        }
    }

    #[uxide::main]
    fn start() {
        uxide::launch(Counter);
        if !is_shown() {
            after(100, || {
                // A test that hangs or fails must not leave the window open.
                glib::timeout_add_seconds_local_once(20, || {
                    fail("the test hangs: does work in the background come back to the main thread?")
                });
                if let Err(panic) = std::panic::catch_unwind(check_clicks) {
                    fail(panic.downcast_ref::<String>().map_or("see above", String::as_str));
                }
                // A timer of GLib, because `after` and `sleep` would wake what waits, and hide
                // that the other thread did not.
                glib::timeout_add_local(Duration::from_millis(20), || {
                    if find::<gtk4::Label>("Computed: 1").is_none() {
                        return glib::ControlFlow::Continue;
                    }
                    ALL_CHECKED.set(true);
                    // The app ends with its window, and `run` returns.
                    gtk4::Window::list_toplevels().into_iter().for_each(|window| {
                        window.downcast_ref::<gtk4::Window>().expect("a window").close();
                    });
                    glib::ControlFlow::Break
                });
            });
        }
    }

    /// Whether somebody tries the counter by hand.
    fn is_shown() -> bool {
        std::env::args().any(|argument| argument == "--show")
    }

    pub fn run() -> glib::ExitCode {
        let ended = uxide::linux::run(__uxide_main);
        if !is_shown() && !ALL_CHECKED.get() {
            fail("the app ended before the checks did");
        }
        ended
    }

    fn fail(message: &str) -> ! {
        eprintln!("linux: {message}");
        std::process::exit(1);
    }

    /// Everything in here happens in one turn of the main loop: nothing waits for another
    /// process or thread.
    fn check_clicks() {
        let label = find::<gtk4::Label>("Count: 0").expect("the label shows the signal");
        let again = find::<gtk4::Button>("Start again").expect("there is a second button");
        assert!(!again.is_sensitive());

        click("Add one");
        assert_eq!(label.text(), "Count: 1", "a click changes the same label at once");
        assert_eq!(HANDLED_ON.get(), Some(std::thread::current().id()), "handlers run on the main thread");
        click("Add one");
        assert_eq!(label.text(), "Count: 2");
        assert!(again.is_sensitive(), "a signal changes other properties too");

        click("Fail");
        assert!(shows("a mistake in the app"), "a panic shows its message");
        click("Copy");
        assert!(shows("The clipboard is not there yet"), "what is missing says so");
        assert!(shows("`Row` is not there yet"), "so does an element");
        click("Add one");
        assert_eq!(label.text(), "Count: 3", "the app goes on after a panic");

        click("Compute");
    }

    /// As GTK does it for a click, with the handlers connected to the signal.
    fn click(text: &str) {
        find::<gtk4::Button>(text).unwrap_or_else(|| panic!("there is no button {text:?}")).emit_clicked();
    }

    /// The widget of this kind whose label is `text`.
    fn find<W: glib::object::IsA<gtk4::Widget>>(text: &str) -> Option<W> {
        widgets().into_iter().filter(|widget| words(widget) == text).find_map(|widget| widget.downcast().ok())
    }

    fn shows(part: &str) -> bool {
        widgets().iter().any(|widget| words(widget).contains(part))
    }

    /// What a label or a button says; nothing for the others.
    fn words(widget: &gtk4::Widget) -> String {
        let label = widget.downcast_ref::<gtk4::Label>().map(|label| label.text());
        let button = || widget.downcast_ref::<gtk4::Button>().and_then(ButtonExt::label);
        label.or_else(button).map(String::from).unwrap_or_default()
    }

    /// All widgets in all windows, also in the ones with errors.
    fn widgets() -> Vec<gtk4::Widget> {
        let mut found = gtk4::Window::list_toplevels();
        let mut at = 0;
        while at < found.len() {
            let mut child = found[at].first_child();
            while let Some(widget) = child {
                child = widget.next_sibling();
                found.push(widget);
            }
            at += 1;
        }
        found
    }
}
