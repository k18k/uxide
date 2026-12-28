//! The counter of docs/src/contributing/architecture.md in a real window, for `xvfb-run` or a
//! desktop: `scripts/desktop.sh` runs it. With `-- --show` the window stays, to try it by hand.
//!
//! Not a normal test, because GTK wants the main thread and `cargo test` gives a test another.

#[cfg(not(all(uxide_desktop, target_os = "linux")))]
fn main() {}

#[cfg(all(uxide_desktop, target_os = "linux"))]
fn main() -> std::process::ExitCode {
    app::run()
}

#[cfg(all(uxide_desktop, target_os = "linux"))]
mod app {
    use std::cell::Cell;
    use std::thread::ThreadId;
    use std::time::Duration;

    use uxide::linux::gtk4;
    use uxide::prelude::*;

    use gtk4::glib::{
        self,
        object::{Cast, CastNone, ObjectExt},
    };
    use gtk4::prelude::{ButtonExt, GtkWindowExt, WidgetExt};

    thread_local! {
        static ALL_CHECKED: Cell<bool> = const { Cell::new(false) };
        static HANDLED_ON: Cell<Option<ThreadId>> = const { Cell::new(None) };
    }

    /// Has no code for Linux.
    #[native_module(ios, android, web)]
    trait Camera {
        fn scan() -> String;
    }

    #[component]
    fn Counter() -> impl IntoView {
        let count = signal(0);
        let sum = signal(0);
        let doubled = signal(0);
        if is_shown() {
            effect(|| println!("linux: {:?}, {:?}", app_state(), window_size()));
        }
        ux! {
            View {
                padding: 24,
                background: Color::Surface,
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
                Button { on_click: || Camera::scan().otherwise(|| alert("No camera", "")).run(), "Scan" }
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
                Button {
                    on_click: async move || {
                        let main = format!("{:?}", std::thread::current().id());
                        let (there, twice) = background_job(double, 21).await.expect("nobody stops it");
                        assert_ne!(there, main);
                        doubled.set(twice);
                    },
                    "Double"
                }
                Text { "Doubled: {doubled}" }
                Text { text: move || if wide() { "Wide" } else { "Narrow" } }
            }
        }
    }

    fn double(_: &Job<u32>, number: u32) -> (String, u32) {
        (format!("{:?}", std::thread::current().id()), number * 2)
    }

    #[uxide::main]
    fn start() {
        // From `uxide.toml` in an app.
        uxide::set_app("Counter", "dev.uxide.Counter", "1.0.0", 1, "");
        uxide::launch(Counter);
        shortcut("Ctrl+K", "Nothing", || {});
        if !is_shown() {
            after(100, || {
                // A test that hangs or fails must not leave the window open.
                glib::timeout_add_seconds_local_once(10, || {
                    let texts: Vec<_> = widgets().iter().map(words).filter(|text| !text.is_empty()).collect();
                    fail(&format!("this takes too long; the windows show {texts:?}"))
                });
                if let Err(panic) = std::panic::catch_unwind(check_clicks) {
                    fail(panic.downcast_ref::<String>().map_or("see above", String::as_str));
                }
                // A timer of GLib, because `after` and `sleep` would wake what waits, and hide
                // that the other thread did not.
                glib::timeout_add_local(Duration::from_millis(20), || {
                    if !is_done() {
                        return glib::ControlFlow::Continue;
                    }
                    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
                        println!("linux: no session bus, so the second start was NOT checked");
                        return end();
                    }
                    let again = std::thread::spawn(start_again);
                    glib::timeout_add_local(Duration::from_millis(20), move || {
                        if !again.is_finished() {
                            return glib::ControlFlow::Continue;
                        }
                        let windows = gtk4::Window::list_toplevels();
                        let windows = windows.iter().filter(|window| window.is::<gtk4::ApplicationWindow>()).count();
                        if windows != 1 {
                            fail("a second start opened a second window");
                        }
                        end()
                    });
                    glib::ControlFlow::Break
                });
            });
        }
    }

    /// The app ends with its window, and `run` returns.
    fn end() -> glib::ControlFlow {
        ALL_CHECKED.set(true);
        gtk4::Window::list_toplevels().into_iter().for_each(|window| {
            window.downcast_ref::<gtk4::Window>().expect("a window").close();
        });
        glib::ControlFlow::Break
    }

    /// Whether somebody tries the counter by hand.
    fn is_shown() -> bool {
        std::env::args().any(|argument| argument == "--show")
    }

    pub fn run() -> std::process::ExitCode {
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
        click("Scan");
        assert!(shows("No camera"), "what is missing has its fallback");
        click("Add one");
        assert_eq!(label.text(), "Count: 3", "the app goes on after a panic");

        click("Compute");
        click("Double");

        assert!(shows("Wide"));
        // Later, because a window that has just opened does not take another size yet.
        glib::timeout_add_local_once(Duration::from_millis(500), || app_window().set_default_size(500, 560));
    }

    /// What needs a few turns of the main loop.
    fn is_done() -> bool {
        shows("Computed: 1") && shows("Doubled: 42") && shows("Narrow")
    }

    fn app_window() -> gtk4::Window {
        let windows = gtk4::Window::list_toplevels();
        let app = windows.into_iter().find(|window| window.is::<gtk4::ApplicationWindow>());
        app.and_downcast().expect("the app has a window")
    }

    /// Whoever starts the app again gets the window that is there. Needs a session bus, over
    /// which the two find each other.
    fn start_again() {
        let program = std::env::current_exe().expect("the test is a program");
        let again = std::process::Command::new(program).arg("--show").output().expect("it starts");
        if !again.status.success() {
            // A panic would end only this thread.
            fail("a second start does not end well");
        }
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
