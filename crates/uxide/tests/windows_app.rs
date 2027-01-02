//! Everything else that an app does on Windows, one step after another in a real window: layout,
//! elements, screens, lists, the network and modules. `scripts/windows.sh` runs it.
//!
//! It works the window as a screen reader does, so what it can click has a name and a role. The
//! server it talks to is in this file. With `-- --show` the window stays.

#[cfg(not(uxide_windows))]
fn main() {}

#[cfg(uxide_windows)]
fn main() -> std::process::ExitCode {
    app::run()
}

#[cfg(uxide_windows)]
mod app {
    use std::cell::{Cell, RefCell};
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::rc::Rc;
    use std::sync::OnceLock;

    use uxide::on_cleanup;
    use uxide::prelude::*;
    use uxide::windows::winui::{
        AutomationControlType, CalendarView, ComboBox, PasswordBox, ProgressBar, RangeBase, RatingControl, Selector,
        Slider, TextBox,
    };
    use uxide::windows::{base, did, probe};

    thread_local! {
        static PAGE: Cell<Option<Signal<Page>>> = const { Cell::new(None) };
        static SEEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        static BUILT: Cell<usize> = const { Cell::new(0) };
        static ALL_CHECKED: Cell<bool> = const { Cell::new(false) };
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Page {
        Start,
        Layout,
        Deep,
        Fields,
        Screens,
        Tabs,
        Lists,
        Looks,
        Own,
        Tools,
        Pictures,
    }

    #[component]
    fn App() -> impl IntoView {
        let page = signal(Page::Start);
        PAGE.set(Some(page));
        ux! {
            View {
                grow: 1,
                match page.get() {
                    Page::Start => Text { "Start" },
                    Page::Layout => Layout {},
                    Page::Deep => Deep {},
                    Page::Fields => Fields {},
                    Page::Screens => Screens {},
                    Page::Tabs => Sections {},
                    Page::Lists => Lists {},
                    Page::Looks => Looks {},
                    Page::Own => Own {},
                    Page::Tools => Tools {},
                    Page::Pictures => Pictures {},
                }
            }
        }
    }

    fn note(what: impl Into<String>) {
        SEEN.with_borrow_mut(|seen| seen.push(what.into()));
    }

    fn noted() -> Vec<String> {
        SEEN.take()
    }

    // The pages

    #[component]
    fn Layout() -> impl IntoView {
        let names = signal(vec!["b".to_string(), "c".to_string()]);
        let is_open = signal(false);
        ux! {
            View {
                padding: 20,
                gap: 10,
                Row {
                    gap: 10,
                    View { width: 50, height: 30, Text { "one" } }
                    View { grow: 1, height: 30, Text { "two" } }
                    View { width: 60, height: 30, Text { "three" } }
                }
                Row { justify: Justify::SpaceBetween, Text { "left" } Text { "right" } }
                View { align: Align::Center, Text { "middle" } }
                Text { text: long_text() }
                Text { "below" }
                Button { on_click: move || names.update(|names| names.insert(0, "a".into())), "Insert" }
                Button {
                    on_click: move || {
                        names.update(|names| {
                            names.remove(1);
                        })
                    },
                    "Remove"
                }
                Button { on_click: move || is_open.update(|open| *open = !*open), "Toggle" }
                if is_open.get() { Text { "is open" } }
                for name in names.get() { key: name.clone(), Text { "row {name}" } }
            }
        }
    }

    fn long_text() -> String {
        "A long text that does not fit into one line of the window. ".repeat(6)
    }

    /// Cards in containers in containers, as in an app. WinUI has ended apps for less: it lays out
    /// the window again for every container that gets another size too late.
    #[component]
    fn Deep() -> impl IntoView {
        let titles = signal(0);
        ux! {
            ScrollView {
                grow: 1,
                View {
                    padding: 20,
                    gap: 20,
                    Button { on_click: move || titles.update(|titles| *titles += 1), "Rename all" }
                    for card in 0..30 {
                        View {
                            View {
                                corner_radius: 20,
                                background: Color::Surface,
                                View { height: 40, background: Color::Accent }
                                Row {
                                    padding: 16,
                                    gap: 12,
                                    align: Align::Center,
                                    View {
                                        grow: 1,
                                        gap: 4,
                                        Text { "Card {card} {titles}" }
                                        Text { text: long_text() }
                                    }
                                    View { width: 42, height: 42, on_click: || {}, label: "Like", Text { "+" } }
                                    TextInput { value: signal(String::new()), placeholder: long_text() }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[component]
    fn Fields() -> impl IntoView {
        let name = signal(String::new());
        let secret = signal(String::new());
        let on = signal(false);
        let checked = signal(false);
        let size = signal(20.0);
        let color = signal(None::<&'static str>);
        let speed = signal(1);
        let plan = signal(1);
        ux! {
            View {
                padding: 20,
                gap: 8,
                TextInput { value: name, placeholder: "Name" }
                TextInput { value: secret, placeholder: "Password", secure: true }
                Text { "Hello, {name}!" }
                Text { text: move || format!("{} letters", secret.get().len()) }
                Button { on_click: move || name.set("Ada".into()), "Fill in" }
                Button { on_click: || note("never"), disabled: true, "Off" }
                Switch { value: on, label: "Loud" }
                Text { "Switch: {on}" }
                Checkbox { value: checked, "Agree" }
                Text { "Checkbox: {checked}" }
                Slider { label: "Size", value: size, min: 0, max: 100, step: 5 }
                Text { "Slider: {size}" }
                Select {
                    label: "Color",
                    value: color,
                    options: [(Some("r"), "Red"), (Some("g"), "Green")],
                    placeholder: "Which?",
                }
                Text { text: move || format!("Select: {:?}", color.get()) }
                Segments { label: "Speed", value: speed, options: [(1, "Slow"), (2, "Fast")] }
                Row { Segments { label: "Size", value: speed, options: [(1, "S"), (2, "As large as it gets")] } }
                Text { "Segments: {speed}" }
                RadioGroup { label: "Plan", value: plan, options: [(1, "Free"), (2, "Paid")] }
                Text { "Radio: {plan}" }
                ProgressBar { label: "Progress", value: 0.25 }
            }
        }
    }

    #[component]
    fn Screens() -> impl IntoView {
        ux! {
            Stack {
                title: "Home",
                View {
                    Button { on_click: || push("Details", Details), "Open" }
                    Button { on_click: || sheet(Settings), "Settings" }
                    Button { on_click: || confirm("Delete?", "For ever.", || note("deleted")), "Delete it" }
                }
            }
        }
    }

    #[component]
    fn Details() -> impl IntoView {
        on_cleanup(|| note("details are gone"));
        ux! { View { Text { "The details" } Button { on_click: pop, "Go back" } } }
    }

    #[component]
    fn Settings() -> impl IntoView {
        on_cleanup(|| note("settings are gone"));
        ux! { View { padding: 20, Text { "The settings" } Button { on_click: dismiss, "Close them" } } }
    }

    #[component]
    fn Sections() -> impl IntoView {
        ux! {
            Tabs {
                Tab { title: "Inbox", icon: icons::MAIL, Text { "No mail" } }
                Tab { title: "Saved", icon: icons::HEART, Text { "Nothing saved" } }
            }
        }
    }

    #[component]
    fn Lists() -> impl IntoView {
        let count = signal(10_000);
        let scroll = scroll_handle();
        ux! {
            View {
                grow: 1,
                Button { on_click: move || count.set(3), "Shorten" }
                Button { on_click: move || scroll.to_row(5_000), "Go to the middle" }
                List {
                    scroll: scroll,
                    count: move || count.get(),
                    row: |index| {
                        BUILT.set(BUILT.get() + 1);
                        ux! { Text { "Row {index}" } }
                    },
                    on_select: |index| note(format!("selected {index}")),
                }
            }
        }
    }

    #[component]
    fn Looks() -> impl IntoView {
        let (chosen, big) = (signal(false), signal(false));
        ux! {
            View {
                padding: 40,
                gap: 20,
                align: Align::Start,
                View {
                    on_click: move || chosen.update(|chosen| *chosen = !*chosen),
                    selected: chosen,
                    padding: 10,
                    Text { "First line" }
                    Text { "second line" }
                }
                Button { selected: chosen, on_click: || {}, "Chosen" }
                View { on_click: || note("never"), disabled: true, Text { "Nothing to do" } }
                View { label: "A group", Text { "in it" } }
                Button { on_click: move || big.set(true), "Bigger" }
                View { width: move || if big.get() { 200.0 } else { 100.0 }, Text { max_lines: 1, "A box" } }
                Text { font_size: 30, bold: true, "Large" }
                Text { "Small" }
                Text { max_lines: 2, "one\ntwo\nthree\nfour" }
            }
        }
    }

    #[native_module(ios, windows = printer)]
    trait Printer {
        fn print(text: String, copies: u32) -> Result<usize, String>;
        fn pages() -> Events<u32>;
    }

    mod printer {
        use uxide::module::{Cancel, Reply};

        pub fn print(text: String, copies: u32, reply: Reply<Result<usize, String>>) {
            reply(if text.is_empty() { Err("nothing to print".into()) } else { Ok(text.len() * copies as usize) });
        }

        pub fn pages(reply: Reply<u32>) -> Cancel {
            reply(1);
            reply(2);
            Box::new(|| super::note("stopped"))
        }
    }

    #[component]
    fn Own() -> impl IntoView {
        let full = signal(1.0);
        let stars = Native::new("Stars").widget(move || {
            let stars = did(RatingControl::new());
            let shown = stars.clone();
            effect(move || did(shown.SetValue(full.get())));
            stars
        });
        Printer::pages().each(|page| note(format!("page {page}")));
        ux! { View { { stars } Button { on_click: move || full.set(4.0), "Fill" } } }
    }

    #[component]
    fn Tools() -> impl IntoView {
        let size = signal(200.0);
        ux! {
            Split {
                size: size,
                min: 150,
                grow: 1,
                View { Text { "First area" } Text { "Size: {size}" } }
                View {
                    Text { spans: ["zażółć ".into(), Span::new("bold").bold().color(Color::Danger), " end".into()] }
                    IconButton { icon: icons::PLUS, label: "Add", on_click: || note("added") }
                    IconButton { icon: icons::PLUS, label: "Off", disabled: true, on_click: || note("off") }
                    Button {
                        menu:
                            [MenuItem::new("Rename", || note("renamed")), MenuItem::new("Gone", || {}).disabled(true)],
                        "More"
                    }
                }
            }
        }
    }

    #[component]
    fn Pictures() -> impl IntoView {
        let page = uxide::web_view::web_page();
        let said = move |text: String| {
            note(&text);
            match text.as_str() {
                "ready" => page.post("zażółć \"'"),
                _ => page.run("document.getElementById('a').click()"),
            }
        };
        ux! {
            View {
                grow: 1,
                Text { "Pictures" }
                WebView {
                    page: page,
                    grow: 1,
                    before: "window.word = 'ready'",
                    html: r#"<script>
                        addEventListener("uxide", (event) => uxide.post("heard " + event.detail));
                        const word = window.word;
                        onload = () => uxide.post(word);
                    </script><a id=a href="https://example.com/done?id=7">Go</a>"#,
                    on_message: said,
                    on_error: |reason: String| note(format!("no page: {reason}")),
                    on_load: || note("loaded"),
                    on_navigate: |url: &str| {
                        note(url);
                        false
                    },
                }
                Lottie { source: "a.json" } else { Text { "Something else" } }
            }
        }
    }

    // The checks

    async fn check() {
        layout().await;
        deep().await;
        fields().await;
        screens().await;
        tabs().await;
        lists().await;
        looks().await;
        own_parts().await;
        tools().await;
        pictures().await;
        sound().await;
        dates().await;
        inspector().await;
        network().await;
        sockets_and_streams().await;
        a_subscription().await;
        files().await;
        kept().await;
        folders().await;
        formats();
        secrets().await;
    }

    async fn show(page: Page, text: &str) {
        println!("windows: {text}");
        PAGE.get().expect("the app runs").set(page);
        until(text, || is_visible(text)).await;
        noted();
    }

    async fn layout() {
        show(Page::Layout, "one").await;
        until("the layout", || area("three").width > 0.0).await;
        let width = window_size().width as f32;
        let (one, two, three) = (area("one"), area("two"), area("three"));
        assert_eq!(one.x, 20.0, "the padding");
        assert_eq!(two.x, 80.0, "after a width of 50 and a gap of 10");
        assert_eq!(three.x, width - 80.0, "`grow` leaves only what the others need");
        let right = area("right");
        assert!((right.x + right.width - (width - 20.0)).abs() <= 1.0, "{right:?}");
        let middle = area("middle");
        assert!((middle.x + middle.width / 2.0 - width / 2.0).abs() <= 1.0, "{middle:?}");
        let long = area(&long_text());
        assert!(long.height > one.height * 1.8, "a long text goes into more lines: {long:?}");
        assert!((area("below").y - (long.y + long.height + 10.0)).abs() <= 1.0);

        let rows = || texts().into_iter().filter(|text| text.starts_with("row ")).collect::<Vec<_>>();
        let view = || probe::texts().into_iter().find(|text| text.text == "row b").map(|text| text.view);
        let kept = view();
        click("Insert");
        until("the rows", || rows() == ["row a", "row b", "row c"]).await;
        assert_eq!(view(), kept, "a row that stays is not built again");
        click("Remove");
        until("the rows", || rows() == ["row a", "row c"]).await;
        assert!(!is_visible("is open"));
        click("Toggle");
        until("space for it", || is_visible("is open") && area("row a").y > area("is open").y).await;
        click("Toggle");
        until("no space for it", || !is_visible("is open")).await;
    }

    async fn deep() {
        show(Page::Deep, "Card 0 0").await;
        for width in (420..1400).step_by(70).chain((420..1400).rev().step_by(70)) {
            probe::resize(width, 400 + width % 300);
            sleep(15).await;
        }
        click("Rename all");
        until("the new names", || is_visible("Card 0 1")).await;
        probe::resize(1000, 720);
        until("the usual window", || (window_size().width - 1000.0).abs() < 1.0).await;
    }

    async fn fields() {
        show(Page::Fields, "Hello, !").await;
        let field = &probe::all::<TextBox>()[0];
        did(field.SetText("Grace"));
        until("what is typed", || is_visible("Hello, Grace!")).await;
        click("Fill in");
        assert_eq!(did(field.Text()), "Ada");
        did(probe::all::<PasswordBox>()[0].SetPassword("1234"));
        until("the password", || is_visible("4 letters")).await;
        assert!(!probe::click("Off"), "what is disabled does nothing");

        click("Loud");
        until("the switch", || is_visible("Switch: true")).await;
        click("Agree");
        until("the check mark", || is_visible("Checkbox: true")).await;
        let slider: RangeBase = base(&probe::all::<Slider>()[0]);
        assert_eq!(did(slider.Value()), 20.0);
        did(slider.SetValue(50.0));
        until("the slider", || is_visible("Slider: 50")).await;
        let select: Selector = base(&probe::all::<ComboBox>()[0]);
        assert_eq!(did(select.SelectedIndex()), -1, "only the hint");
        did(select.SetSelectedIndex(1));
        until("the color", || is_visible("Select: Some(\"g\")")).await;
        click("Fast");
        until("the speed", || is_visible("Segments: 2")).await;
        // Both are as wide as the longer one needs, so its words stay on one line.
        let (short, long) = (area("S"), area("As large as it gets"));
        assert_eq!(short.height, long.height, "a long choice has no room");
        click("Paid");
        until("the plan", || is_visible("Radio: 2")).await;
        let bar: RangeBase = base(&probe::all::<ProgressBar>()[0]);
        assert_eq!(did(bar.Value()) / did(bar.Maximum()), 0.25);
        for name in ["Loud", "Size", "Color", "Progress"] {
            assert!(probe::heard().iter().any(|(known, _, _)| known == name), "a screen reader does not say {name:?}");
        }
    }

    async fn screens() {
        show(Page::Screens, "Home").await;
        click("Open");
        until("the pushed screen", || is_visible("The details") && is_visible("Details")).await;
        until("the end of the movement", || !is_visible("Settings")).await;
        click("Go back");
        until("the first screen", || is_visible("Settings") && !is_visible("The details")).await;
        until("the end of the other", || noted() == ["details are gone"]).await;

        click("Settings");
        until("the sheet", || is_visible("The settings")).await;
        click("Close them");
        until("no sheet", || !is_visible("The settings")).await;
        until("the end of the sheet", || noted() == ["settings are gone"]).await;

        click("Delete it");
        until("the dialog", || probe::dialog().is_some_and(|(_, message)| message == "For ever.")).await;
        until("its button", || probe::click("OK")).await;
        until("the answer", || noted() == ["deleted"]).await;
        until("no dialog", || probe::dialog().is_none()).await;
    }

    async fn tabs() {
        show(Page::Tabs, "No mail").await;
        assert!(!is_visible("Nothing saved"));
        click("Saved");
        until("the other tab", || is_visible("Nothing saved") && !is_visible("No mail")).await;
    }

    async fn lists() {
        show(Page::Lists, "Row 0").await;
        let shown = texts().iter().filter(|text| text.starts_with("Row ")).count();
        assert!((5..60).contains(&shown), "rows have their height, so {shown} do not fit into the window");
        assert!(area("Row 1").y >= area("Row 0").y + area("Row 0").height);
        click("Go to the middle");
        until("a row in the middle", || is_visible("Row 5000") && !is_visible("Row 0")).await;
        click("Shorten");
        until("a short list", || is_visible("Row 2") && !is_visible("Row 3") && !is_visible("Row 5000")).await;
        assert!(BUILT.get() < 1000, "only rows near the visible ones are built, not {}", BUILT.get());
    }

    async fn looks() {
        let label = |text: &str| Shape::text(text, 100, 50).font_size(20);
        let (short, long) = (label("ill").bounds(), label("www").bounds());
        assert!(short.width > 3.0 && short.width < long.width && long.width < 100.0, "{short:?} {long:?}");
        let end = label("www").align(Align::End).bounds();
        assert!((end.x + end.width - 100.0).abs() < 0.5, "{end:?}");

        show(Page::Looks, "Large").await;
        assert!(area("Large").height > area("Small").height * 1.4);
        let lines = area("one\ntwo\nthree\nfour").height / area("Small").height;
        assert!((1.8..2.2).contains(&lines), "two lines of four, not {lines}");

        // Every weight has a file of its own.
        let width = |font: &str, weight| label("A long text").font(font).weight(weight).bounds().width;
        for weight in [Weight::Regular, Weight::Bold] {
            assert_eq!(width("Uxideia", weight), width("Georgia", weight), "{weight:?}");
            assert_ne!(width("Uxideia", weight), width("Segoe UI", weight), "{weight:?}");
        }

        let heard =
            |name: &str| probe::heard().into_iter().find(|(known, _, _)| known == name).map(|(_, kind, _)| kind);
        assert_eq!(heard("First line, second line"), Some(AutomationControlType::Button), "a container with a click");
        assert_eq!(heard("A group"), Some(AutomationControlType::Group));
        assert_eq!(heard("Nothing to do"), Some(AutomationControlType::Button));
        assert!(!probe::click("Nothing to do"), "what is disabled does nothing");
        assert_eq!(probe::is_on("First line, second line"), Some(false));
        click("First line, second line");
        until("the chosen one", || probe::is_on("First line, second line") == Some(true)).await;
        assert_eq!(probe::is_on("Chosen"), Some(true));
        click("Chosen");
        assert_eq!(probe::is_on("Chosen"), Some(true), "the app decides, and not the click");
        click("Bigger");
        until("another width", || area("A box").width <= 200.0).await;
    }

    async fn own_parts() {
        println!("windows: a module and a control of the app");
        noted();
        PAGE.get().expect("the app runs").set(Page::Own);
        assert_eq!(noted(), ["page 1", "page 2"]);
        until("the stars", || !probe::all::<RatingControl>().is_empty()).await;
        let stars = &probe::all::<RatingControl>()[0];
        assert_eq!(did(stars.Value()), 1.0);
        click("Fill");
        assert_eq!(did(stars.Value()), 4.0);
        assert_eq!(Printer::print("abc", 2).await, Ok(6));
        assert_eq!(Printer::print("", 2).await, Err("nothing to print".to_string()));
        PAGE.get().expect("the app runs").set(Page::Start);
        assert_eq!(noted(), ["stopped"]);
    }

    async fn tools() {
        show(Page::Tools, "First area").await;
        until("the areas", || is_visible("zażółć bold end")).await;
        assert!((200.0..215.0).contains(&area("zażółć bold end").x), "{:?}", area("zażółć bold end"));
        assert!(!probe::click("Off"), "what is disabled does nothing");
        click("Add");
        assert_eq!(noted(), ["added"]);
        click("More");
        until("the menu", || is_visible("Rename")).await;
        click("Rename");
        until("the choice", || noted() == ["renamed"]).await;
        show(Page::Start, "Start").await;
    }

    async fn pictures() {
        show(Page::Pictures, "Pictures").await;
        assert!(is_visible("Something else"));
        let all = RefCell::new(Vec::new());
        until("the page", || {
            let mut heard = all.borrow_mut();
            heard.extend(noted());
            let all = ["heard zażółć \"'", "loaded", "https://example.com/done?id=7"];
            all.iter().all(|text| heard.iter().any(|own| own == text))
        })
        .await;
        let heard = all.take();
        assert!(!heard.iter().any(|text| text.starts_with("no page")), "{heard:?}");
        show(Page::Start, "Start").await;
    }

    /// A second of nothing, as a file that Windows can play.
    async fn sound() {
        println!("windows: sound");
        const RATE: u32 = 8000;
        let mut file = b"RIFF".to_vec();
        file.extend((36 + RATE).to_le_bytes());
        file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        file.extend([RATE.to_le_bytes(), RATE.to_le_bytes()].concat());
        file.extend(b"\x01\0\x08\0data");
        file.extend(RATE.to_le_bytes());
        file.resize(file.len() + RATE as usize, 128);
        let path = cache_dir().expect("a folder").join("silence.wav");
        std::fs::write(&path, file).expect("it is written");

        let (song, scope) = uxide::Scope::run(|| player(file_url(&path)));
        until("the length", || song.duration().is_some()).await;
        assert!(song.duration().is_some_and(|length| (0.9..1.1).contains(&length)), "{:?}", song.duration());
        assert_eq!(song.state(), uxide::media::PlayerState::Paused);
        song.play();
        until("that it plays", || song.is_playing() && song.position() > 0.1).await;
        until("the end", || song.state() == uxide::media::PlayerState::Ended).await;
        song.load("file:///C:/nothing.mp3");
        until("that there is no such file", || matches!(song.state(), uxide::media::PlayerState::Failed(_))).await;
        drop(scope);
    }

    fn file_url(path: &std::path::Path) -> String {
        format!("file:///{}", path.display().to_string().replace('\\', "/").replace(' ', "%20"))
    }

    async fn dates() {
        println!("windows: dates");
        let christmas = Date { year: 2026, month: 12, day: 25 };
        for is_chosen in [true, false] {
            pick_date(christmas, |day| note(day.to_string()));
            until("the calendar", || !probe::all::<CalendarView>().is_empty()).await;
            if is_chosen {
                until("its button", || probe::click("OK")).await;
            } else {
                // Its button is in the language of the user.
                probe::close_dialog();
            }
            until("no calendar", || probe::all::<CalendarView>().is_empty() && probe::dialog().is_none()).await;
            assert_eq!(noted().first().map(String::as_str), is_chosen.then_some("2026-12-25"));
        }
    }

    async fn inspector() {
        show(Page::Start, "Start").await;
        uxide::inspect::open_inspector();
        until("the inspector", || is_visible("Point at an element")).await;
        dismiss();
        until("the app", || !is_visible("Point at an element")).await;
    }

    async fn network() {
        println!("windows: requests");
        let stopped = Request::get(format!("{}/hello", address())).start(|_| note("not stopped"));
        stopped.cancel();
        let url = |path: &str| format!("{}{path}", address());
        let answer = Request::get(url("/hello")).header("X-Name", "Ada").await.expect("an answer");
        assert_eq!((answer.status, answer.text().as_str()), (200, "GET Ada "));
        assert_eq!(answer.header("x-kind"), Some("test"));
        let answer = Request::post(url("/hello")).json(&7).await.expect("an answer");
        assert_eq!(answer.text(), "POST application/json 7");
        assert_eq!(Request::get(url("/missing")).await.expect("an answer").status, 404);
        // Nobody listens at port 1.
        assert!(Request::get("http://127.0.0.1:1/").await.is_err());
        assert!(Request::get("not an address").await.is_err());
        assert!(noted().is_empty(), "nobody hears of a request that was stopped");
    }

    async fn sockets_and_streams() {
        println!("windows: sockets");
        let chat = socket_text(address().replace("http:", "ws:") + "/socket", |text| note(format!("text {text}")));
        until("the socket", || chat.is_open()).await;
        chat.send_text("zażółć!");
        until("the echo", || noted() == ["text zażółć!"]).await;
        let bytes =
            socket_bytes(address().replace("http:", "ws:") + "/socket", |bytes| note(format!("{}", bytes.len())));
        until("the other socket", || bytes.is_open()).await;
        bytes.send_bytes(vec![7; 300_000]);
        until("the bytes", || noted() == ["300000"]).await;
    }

    /// Their bodies are for a server, so this program has only the calls.
    mod api {
        use uxide::rpc;

        #[rpc::subscription]
        pub async fn numbers(app: super::NotHere, step: u32) -> rpc::Result<rpc::Feed<u32>> {
            Ok(app.feed(step))
        }

        rpc::router! { numbers }
    }

    /// The server below ends the first stream after one number, and expects to hear which it was.
    async fn a_subscription() {
        println!("windows: a subscription");
        http::set_base_url(&address());
        let numbers = uxide::rpc::subscription(|| api::numbers(7), |number| note(format!("number {number}")));
        until("both numbers", || SEEN.with_borrow(|seen| seen.len() == 2)).await;
        assert_eq!(noted(), ["number 1", "number 2"]);
        assert!(numbers.error().is_none());
        http::set_base_url("");
    }

    async fn files() {
        println!("windows: files");
        let name = "a report.txt";
        let last = Rc::new(Cell::new(None));
        let (progress, file) = (last.clone(), Rc::new(RefCell::new(None)));
        let got = file.clone();
        Request::get(format!("{}/large", address())).download(
            name,
            move |now| progress.set(now.fraction()),
            move |answer| drop(got.replace(Some(answer))),
        );
        until("the file", || file.borrow().is_some()).await;
        let file = file.take().expect("it has arrived").expect("without an error");
        assert_eq!((file.name.as_str(), file.size, file.mime.as_str()), (name, 1_000_000, "text/plain"));
        assert_eq!(last.get(), Some(1.0));
        file.read(|contents| assert_eq!(contents.expect("the file is there").len(), 1_000_000));
        let sent = Rc::new(RefCell::new(None));
        let own = sent.clone();
        Request::post(format!("{}/size", address())).upload(
            &file,
            |_| {},
            move |answer| drop(own.replace(Some(answer))),
        );
        until("the answer", || sent.borrow().is_some()).await;
        assert_eq!(sent.take().expect("it is there").expect("without an error").text(), "1000000");
        let failed = Rc::new(RefCell::new(None));
        let own = failed.clone();
        Request::get(format!("{}/missing", address())).download(
            "x",
            |_| {},
            move |answer| drop(own.replace(Some(answer))),
        );
        until("the error", || failed.borrow().is_some()).await;
        assert_eq!(failed.take(), Some(Err("The server answered 404".to_string())));
    }

    async fn kept() {
        println!("windows: storage, database, folders");
        storage::set("name", "Ada");
        assert_eq!(storage::get("name").as_deref(), Some("Ada"));
        storage::remove("name");
        assert_eq!(storage::get("name"), None);

        let steps = vec![
            Sql::new("CREATE TABLE IF NOT EXISTS notes (id INTEGER PRIMARY KEY, text TEXT)"),
            Sql::new("DELETE FROM notes"),
            Sql::new("INSERT INTO notes (text) VALUES (?)").bind("milk"),
            Sql::new("SELECT id, text FROM notes"),
        ];
        let rows = Database::run("notes.db", steps).await.expect("SQLite works");
        assert_eq!(rows[3].read::<(i64, String)>(), Ok(vec![(1, "milk".to_string())]));
        assert!(Database::run("../notes.db", vec![]).await.is_err());
    }

    async fn folders() {
        println!("windows: a folder of the user");
        let folder = data_dir().expect("a folder").join("chosen one");
        std::fs::create_dir_all(&folder).expect("it can be made");
        let chosen = UserFolder::from_url(file_url(&folder));
        assert_eq!(chosen.name(), "chosen one");
        let (_, scope) = uxide::Scope::run(|| Folders::changes(chosen.clone()).each(|()| note("changed")));
        let write = |name: &str| Folders::write(chosen.clone(), name, Bytes::from("zażółć".as_bytes()));
        write("a.md").await.expect("it is written");
        write("b.txt").await.expect("it is written");
        assert!(write("../c.md").await.is_err(), "a name does not lead out of the folder");
        assert!(write("..\\c.md").await.is_err(), "also not in the way of Windows");
        let files = Folders::files(chosen.clone(), vec![".md".into()]).await.expect("they are listed");
        assert_eq!(files.iter().map(|file| (file.name.as_str(), file.size)).collect::<Vec<_>>(), [("a.md", 10)]);
        assert!(files[0].changed > 1.7e12, "{files:?}");
        assert!(Folders::rename(chosen.clone(), "a.md", "b.txt").await.is_err(), "it does not overwrite");
        Folders::rename(chosen.clone(), "a.md", "d.md").await.expect("it is renamed");
        assert_eq!(Folders::read(chosen.clone(), "d.md").await.expect("it is there").0, "zażółć".as_bytes());
        until("the changes", || noted().contains(&"changed".to_string())).await;
        drop(scope);
        std::fs::remove_dir_all(folder).expect("it can go");
    }

    /// In the language of the user, so only what is the same in all of them.
    fn formats() {
        println!("windows: formats");
        let digits = |text: String| text.chars().filter(char::is_ascii_digit).collect::<String>();
        let day = Date { year: 2026, month: 12, day: 25 };
        assert_eq!(digits(format::number(12345.678)), "12345678");
        assert_eq!(digits(format::currency(12345.5, "EUR")), "1234550");
        assert_eq!(digits(format::percent(0.42)), "42");
        assert!(digits(format::date(day)).contains("25"));
        assert!(digits(format::time(Time { hour: 17, minute: 5 })).ends_with("05"));
    }

    async fn secrets() {
        println!("windows: secrets");
        Secrets::remove("token").await;
        assert_eq!(Secrets::get("token").await, None);
        Secrets::set("token", "first").run();
        Secrets::set("token", "zażółć").run();
        assert_eq!(Secrets::get("token").await.as_deref(), Some("zażółć"), "one after another");
        assert_eq!(Secrets::get("other").await, None);
        Secrets::remove("token").await;
        assert_eq!(Secrets::get("token").await, None);
    }

    // The server

    static SERVER: OnceLock<String> = OnceLock::new();

    fn address() -> String {
        SERVER.get().expect("the server runs").clone()
    }

    fn serve() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
        let _ = SERVER.set(format!("http://{}", listener.local_addr().expect("an address")));
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                // A request that is stopped ends in the middle.
                std::thread::spawn(move || drop(answer(stream)));
            }
        });
    }

    fn answer(mut stream: TcpStream) -> std::io::Result<()> {
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut first = String::new();
        reader.read_line(&mut first)?;
        let (mut words, mut headers) = (first.split(' '), Vec::new());
        let (method, path) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
        loop {
            let mut line = String::new();
            reader.read_line(&mut line)?;
            let Some((name, value)) = line.trim().split_once(": ") else { break };
            headers.push((name.to_lowercase(), value.to_string()));
        }
        let header = |name: &str| {
            headers.iter().find(|(known, _)| known == name).map(|(_, value)| value.clone()).unwrap_or_default()
        };
        let mut body = vec![0; header("content-length").parse().unwrap_or(0)];
        reader.read_exact(&mut body)?;
        let (mut status, mut kind) = (200, "text/plain");
        let text = match path {
            "/hello" => {
                let about = if method == "GET" { header("x-name") } else { header("content-type") };
                format!("{method} {about} {}", String::from_utf8_lossy(&body))
            }
            "/large" => "x".repeat(1_000_000),
            "/size" => body.len().to_string(),
            "/rpc/numbers" => {
                kind = "text/event-stream";
                match header("last-event-id").as_str() {
                    "" => "event: start\nid: a-0\ndata: \n\nid: a-1\ndata: 1\n\n",
                    "a-1" => "id: a-2\ndata: 2\n\n",
                    _ => ": nothing new\n\n",
                }
                .to_string()
            }
            "/socket" => return echo(stream, reader, &header("sec-websocket-key")),
            _ => {
                status = 404;
                String::new()
            }
        };
        write!(
            stream,
            "HTTP/1.1 {status} X\r\nX-Kind: test\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
            text.len()
        )
    }

    /// Sends back what comes over a socket.
    fn echo(mut stream: TcpStream, mut reader: BufReader<TcpStream>, key: &str) -> std::io::Result<()> {
        let accept = base64(&sha1(format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes()));
        write!(
            stream,
            "HTTP/1.1 101 X\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
        )?;
        loop {
            let mut head = [0; 2];
            reader.read_exact(&mut head)?;
            let length = match head[1] & 127 {
                126 => {
                    let mut long = [0; 2];
                    reader.read_exact(&mut long)?;
                    u16::from_be_bytes(long).into()
                }
                127 => {
                    let mut long = [0; 8];
                    reader.read_exact(&mut long)?;
                    u64::from_be_bytes(long)
                }
                short => short.into(),
            };
            let mut mask = [0; 4];
            reader.read_exact(&mut mask)?;
            let mut data = vec![0; length as usize];
            reader.read_exact(&mut data)?;
            data.iter_mut().zip(mask.iter().cycle()).for_each(|(byte, mask)| *byte ^= mask);
            // The same frame without a mask. A ping gets a pong.
            let first = if head[0] & 15 == 9 { head[0] + 1 } else { head[0] };
            let mut frame = vec![first, 127];
            match data.len() {
                length @ 0..126 => frame[1] = length as u8,
                length => frame.extend((length as u64).to_be_bytes()),
            }
            frame.extend(data);
            stream.write_all(&frame)?;
        }
    }

    fn sha1(text: &[u8]) -> [u8; 20] {
        let mut state = [0x67452301_u32, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
        let mut data = text.to_vec();
        data.push(0x80);
        data.resize(data.len().next_multiple_of(64) + if data.len() % 64 > 56 { 64 } else { 0 }, 0);
        let end = data.len();
        data[end - 8..].copy_from_slice(&(text.len() as u64 * 8).to_be_bytes());
        for block in data.chunks(64) {
            let mut words: Vec<u32> =
                block.chunks(4).map(|word| u32::from_be_bytes(word.try_into().expect("four bytes"))).collect();
            for at in 16..80 {
                words.push((words[at - 3] ^ words[at - 8] ^ words[at - 14] ^ words[at - 16]).rotate_left(1));
            }
            let [mut a, mut b, mut c, mut d, mut e] = state;
            for (at, word) in words.into_iter().enumerate() {
                let (mix, round) = match at / 20 {
                    0 => ((b & c) | (!b & d), 0x5A827999),
                    1 => (b ^ c ^ d, 0x6ED9EBA1),
                    2 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                    _ => (b ^ c ^ d, 0xCA62C1D6),
                };
                let next = a.rotate_left(5).wrapping_add(mix).wrapping_add(e).wrapping_add(round).wrapping_add(word);
                (e, d, c, b, a) = (d, c, b.rotate_left(30), a, next);
            }
            for (own, new) in state.iter_mut().zip([a, b, c, d, e]) {
                *own = own.wrapping_add(new);
            }
        }
        let mut all = [0; 20];
        all.chunks_mut(4).zip(state).for_each(|(bytes, word)| bytes.copy_from_slice(&word.to_be_bytes()));
        all
    }

    fn base64(bytes: &[u8]) -> String {
        const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut text = String::new();
        for part in bytes.chunks(3) {
            let bits = part.iter().fold(0_u32, |bits, byte| bits << 8 | u32::from(*byte)) << (8 * (3 - part.len()));
            for at in 0..4 {
                let letter = char::from(LETTERS[(bits >> (18 - 6 * at)) as usize & 63]);
                text.push(if at > part.len() { '=' } else { letter });
            }
        }
        text
    }

    // Around it

    #[uxide::main(windows)]
    fn start() {
        uxide::set_app("Elements", "dev.uxide.Elements", "1.0.0", 1, "");
        serve();
        uxide::launch(App);
        if is_shown() {
            return;
        }
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(90));
            fail("this takes too long");
        });
        // A panic is shown in the window and does not end the program, which is right for an app
        // and wrong for a test.
        std::panic::set_hook(Box::new(|panic| fail(&panic.to_string())));
        spawn(async {
            until("a window", || is_visible("Start")).await;
            check().await;
            ALL_CHECKED.set(true);
            probe::close();
        });
    }

    fn is_shown() -> bool {
        std::env::args().any(|argument| argument == "--show")
    }

    /// Two fonts of Windows under a name that Windows does not know, as if they came with the app.
    fn bring_fonts() -> std::io::Result<()> {
        let folder = std::env::current_exe()?.with_file_name("fonts");
        std::fs::create_dir_all(&folder)?;
        let windows = std::env::var("SystemRoot").unwrap_or_else(|_| "C:/Windows".to_string());
        for (file, own) in [("georgia.ttf", "regular.ttf"), ("georgiab.ttf", "bold.ttf")] {
            let mut font = std::fs::read(format!("{windows}/Fonts/{file}"))?;
            // The names in it are in UTF-16.
            let wide = |name: &str| name.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
            let (old, new) = (wide("Georgia"), wide("Uxideia"));
            for at in 0..font.len() - old.len() {
                if font[at..].starts_with(&old) {
                    font[at..at + old.len()].copy_from_slice(&new);
                }
            }
            std::fs::write(folder.join(own), font)?;
        }
        Ok(())
    }

    pub fn run() -> std::process::ExitCode {
        bring_fonts().expect("the fonts can be copied");
        let ended = uxide::windows::run(__uxide_main);
        if !is_shown() {
            if !ALL_CHECKED.get() {
                fail("the app ended before the checks did");
            }
            println!("windows: all elements are fine");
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
        let seen = SEEN.with_borrow(Clone::clone);
        fail(&format!("no sign of: {what}; the window has {:?}, the app has noted {seen:?}", texts()));
    }

    /// The texts that are shown, from the first to the last.
    fn texts() -> Vec<String> {
        probe::texts().into_iter().map(|text| text.text).filter(|text| is_visible(text)).collect()
    }

    fn is_visible(text: &str) -> bool {
        let size = window_size();
        probe::area(text).is_some_and(|(x, y, width, height)| {
            width > 0.0
                && height > 0.0
                && x < size.width as f32
                && y < size.height as f32
                && x + width > 0.0
                && y + height > 0.0
        })
    }

    #[derive(Debug)]
    struct Area {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    }

    fn area(text: &str) -> Area {
        let (x, y, width, height) = probe::area(text).unwrap_or_else(|| fail(&format!("{text:?} is not shown")));
        Area { x, y, width, height }
    }

    fn click(name: &str) {
        if !probe::click(name) {
            let heard: Vec<_> = probe::heard().into_iter().map(|(name, kind, _)| (name, kind)).collect();
            fail(&format!("nothing to click is called {name:?}, only {heard:?}"));
        }
    }
}
