//! A text in a real window on Windows: `scripts/windows.sh` runs it. With `-- --show` the window
//! stays, to look at it by hand.
//!
//! Not a normal test, because WinUI wants the main thread and `cargo test` gives a test another.

#[cfg(not(all(uxide_desktop, target_os = "windows")))]
fn main() {}

#[cfg(all(uxide_desktop, target_os = "windows"))]
fn main() -> std::process::ExitCode {
    app::run()
}

#[cfg(all(uxide_desktop, target_os = "windows"))]
mod app {
    use std::cell::{Cell, RefCell};

    use uxide::prelude::*;
    use uxide::windows::probe;

    thread_local! {
        static ALL_CHECKED: Cell<bool> = const { Cell::new(false) };
        static MAY_CLOSE: Cell<bool> = const { Cell::new(false) };
        static ASKED: Cell<u32> = const { Cell::new(0) };
        /// The signals of the app, for the checks.
        static COUNT: RefCell<Option<Signal<i32>>> = const { RefCell::new(None) };
    }

    #[component]
    fn Counter() -> impl IntoView {
        let count = signal(1);
        COUNT.set(Some(count));
        window_title(move || format!("Counter: {count}", count = count.get()));
        before_close(|| {
            ASKED.set(ASKED.get() + 1);
            MAY_CLOSE.get() || is_shown()
        });
        ux! {
            Text {
                font_size: 24,
                weight: Weight::Bold,
                max_lines: 2,
                color: Color::Accent,
                "Count: {count}"
            }
        }
    }

    #[uxide::main]
    fn start() {
        // From `uxide.toml` in an app.
        uxide::set_app("Counter", "dev.uxide.Counter", "1.0.0", 1, "");
        uxide::launch(Counter);
        if !is_shown() {
            // A test that hangs must not leave the window open.
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_secs(30));
                fail("this takes too long");
            });
            spawn(async {
                check().await;
                ALL_CHECKED.set(true);
                // The app ends with its window, and `run` returns.
                MAY_CLOSE.set(true);
                probe::close();
            });
        }
    }

    /// Whether somebody looks at the window.
    fn is_shown() -> bool {
        std::env::args().any(|argument| argument == "--show")
    }

    pub fn run() -> std::process::ExitCode {
        std::panic::set_hook(Box::new(|panic| {
            let is_wanted = panic.payload().downcast_ref::<&str>().is_some_and(|it| it.contains("a mistake"));
            // `guard` would go on after a check that fails.
            if !is_wanted && !is_shown() {
                fail(&panic.to_string());
            }
        }));
        let ended = uxide::windows::run(__uxide_main);
        if !is_shown() {
            if !ALL_CHECKED.get() {
                fail("the app ended before the checks did");
            }
            println!("windows: everything is fine");
        }
        ended
    }

    fn fail(message: &str) -> ! {
        eprintln!("windows: {message}");
        std::process::exit(1);
    }

    /// Waits for something that WinUI does in its own time.
    async fn until(what: &str, is_there: impl Fn() -> bool) {
        for _ in 0..250 {
            if is_there() {
                return;
            }
            sleep(20).await;
        }
        fail(&format!("no sign of: {what}; the window has {:?} and the dialog {:?}", probe::texts(), probe::dialog()));
    }

    fn text() -> probe::Text {
        let mut all = probe::texts();
        assert_eq!(all.len(), 1, "one text and nothing else: {all:?}");
        all.remove(0)
    }

    async fn check() {
        until("the app", || COUNT.with_borrow(Option::is_some)).await;
        let main = std::thread::current().id();
        let count = COUNT.with_borrow(|count| count.expect("the app is built"));

        let first = text();
        assert_eq!((first.text.as_str(), first.font_size, first.weight), ("Count: 1", 24.0, 700));
        assert_eq!(first.max_lines, 2);
        assert_eq!(probe::title().as_deref(), Some("Counter: 1"));

        // Everything in these lines happens in one turn of the message loop.
        count.set(2);
        assert_eq!(text(), probe::Text { text: "Count: 2".into(), ..first.clone() }, "the same view has the new text");
        assert_eq!(probe::title().as_deref(), Some("Counter: 2"));

        // Light and dark, and a theme of the app.
        set_theme_mode(Mode::Dark);
        until("dark colors", || probe::background() == Some((0x20, 0x20, 0x20))).await;
        assert_eq!(text().color, (0x60, 0xCD, 0xFF));
        set_theme_mode(Mode::Light);
        until("light colors", || probe::background() == Some((0xF3, 0xF3, 0xF3))).await;
        assert_eq!(text().color, (0x00, 0x5F, 0xB8));
        set_theme(Theme::new().color(Color::Accent, 0x112233, 0x445566).font("Georgia"));
        assert_eq!((text().color, text().font.as_str()), ((0x11, 0x22, 0x33), "Georgia"));
        set_theme(Theme::new());
        assert_eq!(text(), probe::Text { color: (0x00, 0x5F, 0xB8), text: "Count: 2".into(), ..first.clone() });

        // Another thread, and back.
        let there = background(|| std::thread::current().id()).await;
        assert_ne!(there, main);
        assert_eq!(std::thread::current().id(), main);

        // The size of the inside, in points on every screen.
        until("a wide window", || window_size().width == 1000.0 && wide()).await;
        probe::resize(500, 560);
        until("a narrow window", || (window_size().width - 500.0).abs() < 1.0 && !wide()).await;

        // A mistake says so, and the app goes on.
        after(0, || panic!("a mistake in the app"));
        until("a dialog", || probe::dialog().is_some_and(|(_, message)| message.contains("a mistake in the app")))
            .await;
        // The next one waits for its turn.
        confirm("Delete it?", "It will be gone.", || fail("nobody has confirmed"));
        sleep(100).await;
        assert!(probe::dialog().is_some_and(|(title, _)| title == "Something went wrong"));
        probe::close_dialog();
        let next = Some(("Delete it?".to_string(), "It will be gone.".to_string()));
        until("the second dialog", || probe::dialog() == next).await;
        probe::close_dialog();
        until("no dialog", || probe::dialog().is_none()).await;
        count.set(3);
        assert_eq!(text().text, "Count: 3");

        // The format of `Platform::local_time`.
        let time = Date::today().to_string();
        assert!(time.starts_with("20") && time.len() == 10, "{time}");
        assert!(!locale().is_empty());

        // The app may keep its window.
        probe::close();
        sleep(100).await;
        assert_eq!((ASKED.get(), text().text.as_str()), (1, "Count: 3"));
    }
}
