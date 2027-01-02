//! Everything else that an app does on Linux, one step after another in a real window: layout,
//! elements, screens, lists, the network and modules. `scripts/gtk.sh` runs it.
//!
//! The server it talks to is in this file. With `-- --show` the window stays.

#[cfg(not(uxide_gtk))]
fn main() {}

#[cfg(uxide_gtk)]
fn main() -> std::process::ExitCode {
    app::run()
}

#[cfg(uxide_gtk)]
mod app {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use soup::prelude::*;
    use uxide::gtk::gtk4;
    use uxide::on_cleanup;
    use uxide::prelude::*;

    use gtk4::prelude::{ButtonExt, CheckButtonExt, EditableExt, ListModelExt, RangeExt, ToggleButtonExt, WidgetExt};
    use gtk4::{glib, graphene, prelude::RootExt};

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
        Fields,
        Screens,
        Tabs,
        Lists,
        Looks,
        Own,
        Tools,
        Notes,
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
                    Page::Fields => Fields {},
                    Page::Screens => Screens {},
                    Page::Tabs => Sections {},
                    Page::Lists => Lists {},
                    Page::Looks => Looks {},
                    Page::Own => Own {},
                    Page::Tools => Tools {},
                    Page::Notes => Notes {},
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

    #[component]
    fn Fields() -> impl IntoView {
        let name = signal(String::new());
        let on = signal(false);
        let checked = signal(false);
        let size = signal(20.0);
        let color = signal(None::<&'static str>);
        let speed = signal(1);
        let plan = signal(1);
        on_key(|key| {
            note(format!("key {key:?}"));
            false
        });
        shortcut("Ctrl+S", "Save", || note("saved"));
        ux! {
            View {
                padding: 20,
                gap: 8,
                TextInput {
                    value: name,
                    placeholder: "Name",
                    on_submit: move || note(format!("sent {}", name.get_untracked())),
                }
                if !on.get() { Button { on_click: || {}, "Between" } }
                Text { "Hello, {name}!" }
                Button { on_click: move || name.set("Ada".into()), "Fill in" }
                Switch { value: on }
                Text { "Switch: {on}" }
                Checkbox { value: checked, "Agree" }
                Text { "Checkbox: {checked}" }
                Slider {
                    label: "Size",
                    value: size,
                    min: 0,
                    max: 100,
                    step: 5,
                    on_release: |size| note(format!("released {size}")),
                }
                Text { "Slider: {size}" }
                Select {
                    label: "Color",
                    value: color,
                    options: [(Some("r"), "Red"), (Some("g"), "Green")],
                    placeholder: "Which?",
                }
                Text { text: move || format!("Select: {:?}", color.get()) }
                Segments { label: "Speed", value: speed, options: [(1, "Slow"), (2, "Fast")] }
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
                    Button {
                        on_click: || pick_date(Date { year: 2026, month: 12, day: 25 }, |day| note(day.to_string())),
                        "When?"
                    }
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
        ux! {
            View {
                grow: 1,
                Button { on_click: move || count.set(3), "Shorten" }
                List {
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
        let big = signal(false);
        ux! {
            View {
                padding: 40,
                gap: 20,
                Button { on_click: move || big.set(true), "Bigger" }
                View { width: 100, height: 40, background: Color::hex(0xff0000), corner_radius: 8 }
                View {
                    width: move || if big.get() { 200.0 } else { 100.0 },
                    height: 40,
                    background: Color::hex(0x0000ff),
                    offset_x: move || if big.get() { 100.0 } else { 0.0 },
                }
                Image { source: format!("{}/dot.svg", address()), width: 40, height: 40, label: "A dot" }
                Text { font_size: 30, bold: true, "Large" }
                Text { "Small" }
                Text { max_lines: 2, "one\ntwo\nthree\nfour" }
            }
        }
    }

    #[native_module(ios, gtk = printer)]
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
        let full = signal(0.25);
        let level = Native::new("Level").widget(move || {
            let bar = gtk4::LevelBar::new();
            let shown = bar.clone();
            effect(move || shown.set_value(full.get()));
            bar
        });
        Printer::pages().each(|page| note(format!("page {page}")));
        ux! { View { { level } Button { on_click: move || full.set(0.75), "Fill" } } }
    }

    #[component]
    fn Pictures() -> impl IntoView {
        let page = uxide::web_view::web_page();
        let film = player(asset("nothing.webm"));
        provide(film);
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
                Video { player: film, controls: true, height: 120 }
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

    thread_local! {
        static FILM: Cell<Option<uxide::media::Player>> = const { Cell::new(None) };
    }

    fn provide(film: uxide::media::Player) {
        FILM.set(Some(film));
    }

    /// Long enough to scroll in its field.
    fn long_note() -> String {
        (0..200).map(|line| format!("Line {line}\n")).collect()
    }

    fn chosen_folder() -> (std::path::PathBuf, UserFolder) {
        let folder = data_dir().expect("a folder").join("chosen");
        std::fs::create_dir_all(&folder).expect("it can be made");
        let chosen = UserFolder::from_url(format!("file://{}", folder.display()));
        (folder, chosen)
    }

    #[component]
    fn Notes() -> impl IntoView {
        Folders::changes(chosen_folder().1).each(|()| note("changed"));
        let (text, is_open) = (signal(long_note()), signal(false));
        window_title(move || if is_open.get() { "Open" } else { "Closed" });
        before_close(move || {
            note("asked");
            !is_open.get_untracked()
        });
        ux! {
            View {
                grow: 1,
                Button { on_click: move || is_open.update(|open| *open = !*open), "Open or close" }
                if is_open.get() {
                    TextInput { value: text, multiline: true, bare: true, grow: 1, label: "Note" }
                    View { height: 40, background: Color::hex(0x00ff00) }
                }
            }
        }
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
                    Text {
                        spans: [
                            "Ask <".into(),
                            Span::new("ada & co").on_click(|| note("mention")),
                            "> or ".into(),
                            Span::link("the guide", "https://example.com/?a=1&b=2").on_click(|| note("guide")),
                        ],
                    }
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

    // The checks

    async fn check() {
        layout().await;
        fields().await;
        screens().await;
        tabs().await;
        lists().await;
        looks().await;
        own_parts().await;
        tools().await;
        notes().await;
        devices().await;
        pictures().await;
        signing_in().await;
        places().await;
        inspector().await;
        network().await;
        sockets_and_streams().await;
        a_subscription().await;
        files().await;
        kept().await;
        formats();
        secrets().await;
    }

    async fn show(page: Page, text: &str) {
        println!("gtk: {text}");
        PAGE.get().expect("the app runs").set(page);
        until(text, || is_visible(text)).await;
        noted();
    }

    async fn layout() {
        show(Page::Layout, "one").await;
        until("the layout", || area("one").width() > 0.0).await;
        let width = window().width() as f32;
        let (one, two, three) = (area("one"), area("two"), area("three"));
        assert_eq!((one.x(), one.y()), (20.0, 20.0), "the padding");
        assert_eq!(two.x(), 80.0, "after a width of 50 and a gap of 10");
        assert_eq!(three.x(), width - 80.0, "`grow` leaves only what the others need");
        let right = area("right");
        assert!((right.x() + right.width() - (width - 20.0)).abs() < 1.0, "{right:?}");
        let middle = area("middle");
        assert!((middle.x() + middle.width() / 2.0 - width / 2.0).abs() < 1.0, "{middle:?}");
        let long = area(&long_text());
        assert!(long.height() > one.height() * 2.0, "a long text goes into more lines: {long:?}");
        assert_eq!(area("below").y(), long.y() + long.height() + 10.0);

        let rows = || texts().into_iter().filter(|text| text.starts_with("row ")).collect::<Vec<_>>();
        let kept = find::<gtk4::Label>("row b");
        click("Insert");
        assert_eq!(rows(), ["row a", "row b", "row c"]);
        assert_eq!(find::<gtk4::Label>("row b"), kept, "a row that stays is not built again");
        click("Remove");
        assert_eq!(rows(), ["row a", "row c"]);
        assert!(!is_visible("is open"));
        click("Toggle");
        assert!(is_visible("is open"));
        until("space for it", || area("row a").y() > area("is open").y()).await;
        click("Toggle");
        assert!(!is_visible("is open"));
    }

    async fn fields() {
        show(Page::Fields, "Hello, !").await;
        let field = all::<gtk4::Text>().into_iter().next().expect("a text field");
        let focused = || words(&window().focus().expect("something has the focus"));
        field.grab_focus();
        for (forward, expected) in [(true, "Between"), (true, "Fill in"), (false, "Between"), (false, "")] {
            let direction = if forward { gtk4::DirectionType::TabForward } else { gtk4::DirectionType::TabBackward };
            window().child_focus(direction);
            assert_eq!(focused(), expected, "the focus goes in the order of the app, also into an `if`");
        }
        field.set_text("Grace");
        assert!(is_visible("Hello, Grace!"));
        click("Fill in");
        assert_eq!(field.text(), "Ada");
        field.emit_activate();
        assert_eq!(noted(), ["sent Ada"]);

        all::<gtk4::Switch>()[0].set_active(true);
        assert!(is_visible("Switch: true"));
        let boxes = all::<gtk4::CheckButton>();
        boxes.iter().find(|native| native.label().as_deref() == Some("Agree")).expect("it").set_active(true);
        assert!(is_visible("Checkbox: true"));
        let slider = &all::<gtk4::Scale>()[0];
        assert_eq!(slider.value(), 20.0);
        slider.set_value(52.0);
        assert!(is_visible("Slider: 50"), "it goes to the next step");
        assert_eq!(noted(), ["released 50"]);

        let select = &all::<gtk4::DropDown>()[0];
        assert_eq!(select.model().map(|model| model.n_items()), Some(3), "the hint and two colors");
        select.set_selected(2);
        until("the color", || is_visible("Select: Some(\"g\")")).await;
        assert_eq!(select.model().map(|model| model.n_items()), Some(2), "the hint is gone");
        assert_eq!(select.selected(), 1);
        find::<gtk4::ToggleButton>("Fast").expect("a segment").set_active(true);
        until("the speed", || is_visible("Segments: 2")).await;
        assert!(!find::<gtk4::ToggleButton>("Slow").expect("a segment").is_active());
        boxes.iter().find(|native| native.label().as_deref() == Some("Paid")).expect("it").set_active(true);
        until("the plan", || is_visible("Radio: 2")).await;
        assert_eq!(all::<gtk4::ProgressBar>()[0].fraction(), 0.25);
    }

    async fn screens() {
        show(Page::Screens, "Home").await;
        click("Open");
        until("the pushed screen", || is_visible("The details") && is_visible("Details")).await;
        until("the end of the movement", || !is_visible("Settings")).await;
        click("Go back");
        until("the first screen", || is_visible("Settings") && noted() == ["details are gone"]).await;

        click("Settings");
        until("the sheet", || is_visible("The settings")).await;
        click("Close them");
        until("no sheet", || !is_visible("The settings")).await;
        until("the end of the sheet", || noted() == ["settings are gone"]).await;

        click("Delete it");
        until("the dialog", || is_visible("For ever.")).await;
        click("OK");
        until("the answer", || noted() == ["deleted"]).await;
        until("no dialog", || !is_visible("For ever.")).await;

        click("When?");
        until("the calendar", || !all::<gtk4::Calendar>().is_empty()).await;
        let day = glib::DateTime::from_utc(2027, 1, 6, 0, 0, 0.0).expect("a day");
        all::<gtk4::Calendar>()[0].select_day(&day);
        click("OK");
        until("the day", || noted() == ["2027-01-06"]).await;
    }

    async fn tabs() {
        show(Page::Tabs, "No mail").await;
        assert!(!is_visible("Nothing saved"));
        let tab = all::<gtk4::Label>().into_iter().find(|label| label.text() == "Saved").expect("a tab");
        let button = tab.ancestor(gtk4::Button::static_type()).expect("a tab is a button");
        button.downcast::<gtk4::Button>().expect("a button").emit_clicked();
        until("the other tab", || is_visible("Nothing saved") && !is_visible("No mail")).await;
    }

    async fn lists() {
        show(Page::Lists, "Row 0").await;
        let shown = texts().iter().filter(|text| text.starts_with("Row ")).count();
        assert!((5..30).contains(&shown), "rows have their height, so {shown} do not fit into the window");
        assert!(area("Row 1").y() >= area("Row 0").y() + area("Row 0").height());
        let list = &all::<gtk4::ListView>()[0];
        assert_eq!(list.model().map(|model| model.n_items()), Some(10_000));
        list.emit_by_name::<()>("activate", &[&3_u32]);
        until("the selected row", || noted().contains(&"selected 3".to_string())).await;
        list.activate_action("list.scroll-to-item", Some(&5_000_u32.to_variant())).expect("a list scrolls");
        until("a row in the middle", || is_visible("Row 5000") && !is_visible("Row 0")).await;
        click("Shorten");
        assert!(BUILT.get() < 1000, "only rows near the visible ones are built, not {}", BUILT.get());
        until("a short list", || is_visible("Row 2") && !is_visible("Row 3")).await;
    }

    async fn looks() {
        let label = |text: &str| Shape::text(text, 100, 50).font_size(20);
        let (short, long) = (label("ill").bounds(), label("www").bounds());
        assert!(short.width > 3.0 && short.width < long.width && long.width < 100.0, "{short:?} {long:?}");
        assert!(short.y < 50.0 && short.y + short.height > 50.0 && short.height < 40.0, "{short:?}");
        let (thin, wide) = (label("ill").font("monospace").bounds(), label("www").font("monospace").bounds());
        assert_eq!(thin.width, wide.width);
        let end = label("www").align(Align::End).bounds();
        assert_eq!(end.x + end.width, 100.0);

        show(Page::Looks, "Large").await;
        until("the colors", || color_at(90, 0) == [255, 0, 0] || color_at(60, 110) == [255, 0, 0]).await;
        assert!(area("Large").height() > area("Small").height() * 1.4);
        let lines = area("one\u{2028}two\u{2028}three\u{2028}four").height() / area("Small").height();
        assert!((1.8..2.2).contains(&lines), "two lines of four, not {lines}");
        click("Bigger");
        until("the last frame", || color_at(330, 160) == [0, 0, 255]).await;
        assert_ne!(color_at(60, 160), [0, 0, 255], "it has moved");
        until("the picture", || color_at(60, 220) == [0, 128, 0]).await;
    }

    async fn own_parts() {
        println!("gtk: a module and a widget of the app");
        noted();
        PAGE.get().expect("the app runs").set(Page::Own);
        assert_eq!(noted(), ["page 1", "page 2"]);
        let bar = &all::<gtk4::LevelBar>()[0];
        assert_eq!(bar.value(), 0.25);
        click("Fill");
        assert_eq!(bar.value(), 0.75);
        assert_eq!(Printer::print("abc", 2).await, Ok(6));
        assert_eq!(Printer::print("", 2).await, Err("nothing to print".to_string()));
        PAGE.get().expect("the app runs").set(Page::Start);
        assert_eq!(noted(), ["stopped"]);
    }

    /// A click on a container, as GTK reports it.
    fn press(name: &str) {
        let target = widgets().into_iter().find(|widget| widget.tooltip_text().as_deref() == Some(name));
        let controllers = target.expect("it is there").observe_controllers();
        for click in
            controllers.iter::<glib::Object>().flatten().filter_map(|own| own.downcast::<gtk4::GestureClick>().ok())
        {
            click.emit_by_name::<()>("released", &[&1i32, &5.0f64, &5.0f64]);
        }
    }

    async fn tools() {
        show(Page::Tools, "First area").await;
        until("the areas", || area("zażółć bold end").width() > 0.0).await;
        assert_eq!(area("zażółć bold end").x(), 209.0, "the first area, and the line with its space");
        let text = find::<gtk4::Label>("zażółć bold end").expect("it is there");
        assert!(!text.can_target(), "a click on a text without links is one on what is around it");
        let links = find::<gtk4::Label>("Ask <ada & co> or the guide").expect("a text with links");
        assert!(links.can_target());
        for address in ["uxide-part:1", "https://example.com/?a=1&b=2", "uxide-part:7"] {
            assert!(links.emit_by_name::<bool>("activate-link", &[&address]), "GTK must not open it, too");
        }
        assert_eq!(noted(), ["mention", "guide"]);
        let looks = text.attributes().expect("it has looks").to_string();
        // In bytes: "zażółć " has eleven of them.
        assert!(looks.contains("11 15 weight bold"), "{looks}");
        let add = widgets().into_iter().find(|widget| widget.tooltip_text().as_deref() == Some("Add"));
        assert!(add.is_some(), "a button without words says at the pointer what it does");
        press("Off");
        assert!(noted().is_empty(), "what is disabled does nothing");
        press("Add");
        assert_eq!(noted(), ["added"]);
        click("More");
        until("the menu", || is_visible("Rename")).await;
        click("Rename");
        until("the choice", || noted() == ["renamed"]).await;
    }

    async fn notes() {
        show(Page::Notes, "Open or close").await;
        let title = || gtk4::prelude::GtkWindowExt::title(&window()).map(String::from);
        assert_eq!(title().as_deref(), Some("Closed"));
        click("Open or close");
        assert_eq!(title().as_deref(), Some("Open"));
        let bottom = window().height() - 10;
        until("what an `if` has just shown", || color_at(20, bottom) == [0, 255, 0]).await;
        let field = &all::<gtk4::TextView>()[0];
        assert!(field.height() < window().height(), "a field with `grow` scrolls and does not grow");
        gtk4::prelude::GtkWindowExt::close(&window());
        assert_eq!(noted(), ["asked"], "the app has kept its window open");
        assert!(window().is_visible());

        let (folder, chosen) = chosen_folder();
        assert_eq!(chosen.name(), "chosen");
        let write = |name: &str| Folders::write(chosen.clone(), name, Bytes::from("zażółć".as_bytes()));
        write("a.md").await.expect("it is written");
        write("b.txt").await.expect("it is written");
        assert!(write("../c.md").await.is_err(), "a name does not lead out of the folder");
        let files = Folders::files(chosen.clone(), vec![".md".into()]).await.expect("they are listed");
        assert_eq!(files.iter().map(|file| (file.name.as_str(), file.size)).collect::<Vec<_>>(), [("a.md", 10)]);
        assert!(files[0].changed > 1.7e12, "{files:?}");
        assert!(Folders::rename(chosen.clone(), "a.md", "b.txt").await.is_err(), "it does not overwrite");
        Folders::rename(chosen.clone(), "a.md", "d.md").await.expect("it is renamed");
        assert_eq!(Folders::read(chosen.clone(), "d.md").await.expect("it is there").0, "zażółć".as_bytes());
        until("the changes", || noted().contains(&"changed".to_string())).await;
        std::fs::remove_dir_all(folder).expect("it can go");
        // It would not let the window close.
        PAGE.get().expect("the app runs").set(Page::Start);
    }

    fn has_library(name: &str) -> bool {
        let folders = ["/usr/lib/x86_64-linux-gnu", "/usr/lib/aarch64-linux-gnu", "/usr/lib64", "/usr/lib"];
        folders.iter().any(|folder| std::path::Path::new(folder).join(name).exists())
    }

    /// The camera and the microphone of this test are made up by GStreamer.
    async fn devices() {
        show(Page::Start, "Start").await;
        // SAFETY: nothing else reads or changes the environment at this moment.
        let pretend = |name: &str, value: &str| unsafe { std::env::set_var(name, value) };
        assert_eq!(Permission::Camera.access(), Access::Granted);

        pretend("UXIDE_CAMERA", "videotestsrc is-live=true pattern=green ! video/x-raw,width=320,height=240");
        let photo = Rc::new(RefCell::new(None));
        let taken = photo.clone();
        take_photo(move |file| drop(taken.replace(Some(file))));
        let shutter = || {
            all::<gtk4::Button>()
                .into_iter()
                .find(|button| button.icon_name().is_some_and(|name| name == "camera-photo-symbolic"))
        };
        until("the picture of the camera", || shutter().is_some_and(|button| button.is_sensitive())).await;
        shutter().expect("it is there").emit_clicked();
        until("the photo", || photo.borrow().is_some()).await;
        let photo = photo.take().expect("it is there");
        assert_eq!(photo.mime, "image/jpeg");
        let path = gtk4::gio::File::for_uri(&photo.url).path().expect("a file");
        let read = gtk4::gdk_pixbuf::Pixbuf::from_file(&path).expect("a picture");
        assert_eq!((read.width(), read.height()), (320, 240));
        let color = &read.read_pixel_bytes()[..3];
        assert!(color[1] > 200 && color[0] < 60 && color[2] < 60, "{color:?}");
        std::fs::remove_file(path).expect("it can go");

        if has_library("libzbar.so.0") {
            let goods = data_dir().expect("a folder").join("goods.png");
            barcode(&goods);
            let show = format!("filesrc location={} ! pngdec ! imagefreeze", goods.display());
            pretend("UXIDE_CAMERA", &show);
            let code = uxide::scanning::Scanner::scan_only("Point at the code", &["ean13"]).await;
            let code = code.expect("it can scan").expect("a code");
            assert_eq!((code.text.as_str(), code.kind.as_str()), ("5901234123457", "ean13"));
        } else {
            println!("gtk: no ZBar, so codes were not checked");
        }

        pretend("UXIDE_MICROPHONE", "audiotestsrc is-live=true");
        let recording = record_audio().await.expect("it records");
        assert!(record_audio().await.is_err(), "one at a time");
        sleep(1200).await;
        let memo = recording.stop().await.expect("a file");
        assert!(memo.size > 1000, "{} bytes", memo.size);
        hear(memo.url).await;
    }

    /// Bars like those on goods.
    fn barcode(file: &std::path::Path) {
        const BARS: &str =
            "10100010110100111011001100100110111101001110101010110011011011001000010101110010011101000100101";
        let (scale, edge) = (4, 40);
        let (width, height) = (BARS.len() * scale + 2 * edge, 200);
        let line: Vec<u8> = (0..width)
            .flat_map(|x| {
                let bar = x.checked_sub(edge).and_then(|x| BARS.as_bytes().get(x / scale));
                [if bar == Some(&b'1') { 0 } else { 255 }; 3]
            })
            .collect();
        let bytes = glib::Bytes::from_owned(line.repeat(height));
        let rgb = gtk4::gdk_pixbuf::Colorspace::Rgb;
        let (width, height) = (width as i32, height as i32);
        let picture = gtk4::gdk_pixbuf::Pixbuf::from_bytes(&bytes, rgb, false, 8, width, height, width * 3);
        picture.savev(file, "png", &[]).expect("it is written");
    }

    /// Plays what was recorded, also with the keys of a keyboard.
    async fn hear(url: String) {
        let (song, scope) = uxide::Scope::run(|| player(url));
        until("the length", || song.duration().is_some()).await;
        assert!(song.duration().is_some_and(|length| (0.7..4.0).contains(&length)), "{:?}", song.duration());
        assert_eq!(song.state(), uxide::media::PlayerState::Paused);
        song.set_volume(0.0);
        song.play();
        until("that it plays", || song.is_playing() && song.position() > 0.2).await;
        until("the end", || song.state() == uxide::media::PlayerState::Ended).await;

        song.set_repeat(true);
        song.set_speed(0.5);
        song.keep_playing("Tone", "Test");
        song.on_next(|| note("next"));
        song.play();
        until("the start again", || song.is_playing() && song.position() < 0.6).await;
        let bus = gtk4::gio::bus_get_future(gtk4::gio::BusType::Session).await.expect("a bus");
        // GIO asks for the name in its own time.
        sleep(300).await;
        let ask = async |interface: &str, method: &str, values: Option<glib::Variant>| {
            let name = format!("org.mpris.MediaPlayer2.{}", uxide::app_info().id.replace('.', "_"));
            let (path, flags) = ("/org/mpris/MediaPlayer2", gtk4::gio::DBusCallFlags::NONE);
            let called = bus.call_future(Some(&name), path, interface, method, values.as_ref(), None, flags, 3000);
            called.await.expect("the player answers")
        };
        const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
        let read = async |name: &str| {
            let values = Some((PLAYER, name).to_variant());
            ask("org.freedesktop.DBus.Properties", "Get", values).await.child_value(0).as_variant().expect("a value")
        };
        assert_eq!(read("PlaybackStatus").await.str(), Some("Playing"));
        assert_eq!(read("CanGoNext").await.get(), Some(true));
        assert_eq!(read("CanGoPrevious").await.get(), Some(false));
        assert!(read("Metadata").await.to_string().contains("Tone"));
        ask(PLAYER, "Next", None).await;
        assert_eq!(noted(), ["next"]);
        ask(PLAYER, "PlayPause", None).await;
        until("the pause", || !song.is_playing()).await;
        drop(scope);
    }

    async fn pictures() {
        show(Page::Pictures, "Pictures").await;
        assert!(texts().contains(&"Something else".to_string()), "{:?}", texts());
        let film = FILM.get().expect("a player");
        until("that there is no such film", || matches!(film.state(), uxide::media::PlayerState::Failed(_))).await;
        film.load(format!("file://{}/crates/uxide/tests/green.webm", env!("CARGO_MANIFEST_DIR")));
        film.set_repeat(true);
        film.play();
        until("the film", || film.position() > 0.1).await;
        let middle = window().width() / 2;
        until("a green film", || {
            let color = color_at(middle, 50);
            color[1] > 100 && color[0] < 60 && color[2] < 60
        })
        .await;
        film.full_screen();
        let count = || gtk4::Window::list_toplevels().iter().filter(|window| window.is_visible()).count();
        assert_eq!(count(), 2, "the film has a window of its own");
        for window in gtk4::Window::list_toplevels() {
            let window = window.downcast::<gtk4::Window>().expect("a window");
            if window.has_css_class("uxide-film") {
                gtk4::prelude::GtkWindowExt::close(&window);
            }
        }
        until("the small film", || count() == 1).await;

        if has_library("libwebkitgtk-6.0.so.4") {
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
        } else {
            println!("gtk: no WebKitGTK, so pages were not checked");
        }
    }

    /// Signs in with a browser that only writes down which address it gets.
    async fn signs_in_with(redirect: &'static str, bring: impl AsyncFnOnce(String)) {
        let seen = data_dir().expect("a folder").join("address.txt");
        let _ = std::fs::remove_file(&seen);
        let answer = Rc::new(RefCell::new(None));
        let kept = answer.clone();
        spawn(async move {
            let provider = OAuth::new("http://127.0.0.1:9/authorize", "me").redirect(redirect);
            drop(kept.replace(Some(sign_in(provider).await)));
        });
        let address = || std::fs::read_to_string(&seen).unwrap_or_default();
        until("the browser", || address().ends_with('\n')).await;
        let address = address();
        let value = |name: &str| {
            let (_, rest) = address.split_once(&format!("&{name}=")).expect("it is in the address");
            rest.split('&').next().unwrap_or_default().trim().to_string()
        };
        assert_eq!((value("code_challenge_method").as_str(), value("code_challenge").len()), ("S256", 43));
        bring(format!("{redirect}?code=abc&state={}", value("state"))).await;
        until("the answer", || answer.borrow().is_some()).await;
        let code = answer.take().expect("it is there").expect("the user is signed in");
        assert_eq!((code.code.as_str(), code.redirect.as_str()), ("abc", redirect));
        assert_eq!(code.verifier.len(), 43);
    }

    /// Makes a program the browser, in folders that belong to this test alone.
    fn become_browser() -> bool {
        if std::env::var_os("XDG_CONFIG_HOME").is_none() {
            println!("gtk: XDG_CONFIG_HOME is not set, so the browser stays as it is");
            return false;
        }
        use gtk4::gio::prelude::AppInfoExt;
        let program = data_dir().expect("a folder").join("browser.sh");
        let seen = data_dir().expect("a folder").join("address.txt");
        std::fs::write(&program, format!("echo \"$1\" > '{}'\n", seen.display())).expect("it is written");
        let line = format!("sh {} %u", program.display());
        let flags = gtk4::gio::AppInfoCreateFlags::SUPPORTS_URIS;
        let browser = gtk4::gio::AppInfo::create_from_commandline(line, Some("Browser"), flags).expect("a program");
        browser.set_as_default_for_type("x-scheme-handler/http").expect("it is the browser");
        true
    }

    /// Where this computer is, says a service that the test makes up.
    async fn places() {
        const SERVICE: &str = r#"<node>
            <interface name="org.freedesktop.GeoClue2.Manager">
              <method name="CreateClient"><arg direction="out" type="o"/></method>
              <method name="DeleteClient"><arg direction="in" type="o"/></method>
            </interface>
            <interface name="org.freedesktop.GeoClue2.Client">
              <method name="Start"/>
              <property name="DesktopId" type="s" access="readwrite"/>
              <property name="RequestedAccuracyLevel" type="u" access="readwrite"/>
            </interface>
            <interface name="org.freedesktop.GeoClue2.Location">
              <property name="Latitude" type="d" access="read"/><property name="Longitude" type="d" access="read"/>
              <property name="Accuracy" type="d" access="read"/><property name="Altitude" type="d" access="read"/>
              <property name="Speed" type="d" access="read"/><property name="Heading" type="d" access="read"/>
              <property name="Timestamp" type="(tt)" access="read"/>
            </interface></node>"#;
        const CLIENT: &str = "/org/freedesktop/GeoClue2/Client/1";
        const PLACE: &str = "/org/freedesktop/GeoClue2/Client/1/Location/0";
        use gtk4::gio;
        use uxide::location::{Accuracy, Location};
        let own_bus = std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap_or_default();
        if own_bus.is_empty() {
            return println!("gtk: no bus, so places were not checked");
        }
        // SAFETY: nothing else reads or changes the environment at this moment.
        unsafe { std::env::set_var("DBUS_SYSTEM_BUS_ADDRESS", own_bus) };
        let error = Location::current(Accuracy::City).await.expect_err("nobody knows it yet");
        assert!(error.contains("no GeoClue"), "{error}");

        // Of its own, because a program does not hear its own calls on the same one.
        let bus = gio::bus_get_future(gio::BusType::Session).await.expect("a bus");
        let node = gio::DBusNodeInfo::for_xml(SERVICE).expect("it is right");
        let interface =
            |name: &str| node.lookup_interface(&format!("org.freedesktop.GeoClue2.{name}")).expect("it is there");
        let (manager, client, place) = (interface("Manager"), interface("Client"), interface("Location"));
        let manager = bus.register_object("/org/freedesktop/GeoClue2/Manager", &manager);
        manager
            .method_call(|_, _, _, _, method, _, call| {
                note(method);
                let client = glib::variant::ObjectPath::try_from(CLIENT).expect("a path");
                call.return_value((method == "CreateClient").then(|| (client,).to_variant()).as_ref());
            })
            .build()
            .expect("it is there");
        let client = bus.register_object(CLIENT, &client);
        client
            .method_call(|bus, _, _, interface, _, _, call| {
                call.return_value(None);
                let path = |path: &str| glib::variant::ObjectPath::try_from(path).expect("a path");
                let news = (path("/"), path(PLACE)).to_variant();
                let sent = bus.emit_signal(None, CLIENT, interface.expect("a name"), "LocationUpdated", Some(&news));
                sent.expect("it is sent");
            })
            .property(|_, _, _, _, _| "".to_variant())
            .set_property(|_, _, _, _, name, value| {
                note(format!("{name} {value}"));
                true
            })
            .build()
            .expect("it is there");
        let place = bus.register_object(PLACE, &place);
        place
            .property(|_, _, _, _, name| match name {
                "Latitude" => 54.35.to_variant(),
                "Longitude" => 18.65.to_variant(),
                "Accuracy" => 80.0.to_variant(),
                "Timestamp" => (1_700_000_000u64, 500_000u64).to_variant(),
                // What it does not know.
                _ => (-1.797_693_134_862_315_7e308).to_variant(),
            })
            .build()
            .expect("it is there");
        gio::bus_own_name_on_connection(
            &bus,
            "org.freedesktop.GeoClue2",
            gio::BusNameOwnerFlags::NONE,
            |_, _| note("there"),
            |_, _| {},
        );
        until("the service", || noted() == ["there"]).await;
        let place = Location::current(Accuracy::Block).await.expect("a place");
        assert_eq!((place.latitude, place.longitude, place.accuracy), (54.35, 18.65, 80.0));
        assert_eq!((place.altitude, place.speed, place.heading), (None, None, None));
        assert_eq!(place.timestamp, 1_700_000_000_500.0);
        let asked = RefCell::new(Vec::new());
        until("that nothing goes on", || {
            asked.borrow_mut().extend(noted());
            asked.borrow().iter().any(|call| call == "DeleteClient")
        })
        .await;
        assert!(asked.borrow().contains(&"RequestedAccuracyLevel uint32 6".to_string()), "{asked:?}");

        let ((), scope) = uxide::Scope::run(|| {
            Location::follow(Accuracy::Exact).each(|place| note(format!("at {}", place.latitude)));
        });
        until("a place on the way", || noted().contains(&"at 54.35".to_string())).await;
        drop(scope);
        until("the end of the way", || noted().contains(&"DeleteClient".to_string())).await;
    }

    /// Points at an element with the mouse.
    async fn inspector() {
        show(Page::Start, "Start").await;
        uxide::inspect::open_inspector();
        until("the inspector", || is_visible("Point at an element")).await;
        click("Point at an element");
        let glass = || widgets().into_iter().find(|widget| widget.has_css_class("uxide-glass"));
        until("the glass", || glass().is_some()).await;
        let start = area("Start");
        let (x, y) = (f64::from(start.x()) + 3.0, f64::from(start.y()) + 3.0);
        for click in glass().expect("it is there").observe_controllers().iter::<glib::Object>().flatten() {
            if let Ok(click) = click.downcast::<gtk4::GestureClick>() {
                click.emit_by_name::<()>("pressed", &[&1i32, &x, &y]);
            }
        }
        until("what is there", || texts().iter().any(|text| text.starts_with("Text \"Start\""))).await;
        dismiss();
        until("the app", || !is_visible("Point at an element")).await;
    }

    /// The browser of this test is a program that asks for the address it gets.
    async fn signing_in() {
        show(Page::Start, "Start").await;
        let ask = |redirect: &str| {
            sign_in(OAuth::new("http://127.0.0.1:9/authorize", "me").redirect(redirect).scopes(["openid"]))
        };
        if become_browser() {
            let bring = async |link: String| assert!(Request::get(link).await.is_ok());
            signs_in_with("http://127.0.0.1:47114/signed-in", bring).await;
            // A link of the app, which the system hands to the program that runs.
            let bring = async |link: String| {
                let app = gtk4::gio::Application::default().expect("the app");
                gtk4::gio::prelude::ApplicationExt::open(&app, &[gtk4::gio::File::for_uri(&link)], "");
            };
            signs_in_with("notes://signed-in", bring).await;
        }
        // Nobody can open the page here, but the server of the app is there and takes the answer.
        let answer = Rc::new(RefCell::new(None));
        let kept = answer.clone();
        let asked = ask("http://127.0.0.1:47113/signed-in");
        spawn(async move { drop(kept.replace(Some(asked.await))) });
        sleep(100).await;
        let page = Request::get("http://127.0.0.1:47113/signed-in?code=abc&state=wrong").await;
        assert!(page.is_ok_and(|page| page.text().contains('✓')));
        until("the answer", || answer.borrow().is_some()).await;
        let answer = answer.take().expect("it is there").expect_err("the state is not the right one");
        assert_eq!(answer.to_string(), "The answer does not belong to this sign-in");
        assert!(ask("").await.is_err(), "it needs an address");
        for window in gtk4::Window::list_toplevels() {
            // The message that the browser did not open.
            let window = window.downcast::<gtk4::Window>().expect("a window");
            if gtk4::prelude::GtkWindowExt::is_modal(&window) {
                gtk4::prelude::GtkWindowExt::close(&window);
            }
        }
    }

    async fn network() {
        println!("gtk: requests");
        let stopped = Request::get(format!("{}/hello", address())).start(|_| note("not stopped"));
        stopped.cancel();
        let url = |path: &str| format!("{}{path}", address());
        let answer = Request::get(url("/hello")).header("X-Name", "Ada").await.expect("an answer");
        assert_eq!((answer.status, answer.text().as_str()), (200, "GET Ada "));
        assert_eq!(answer.header("x-kind"), Some("test"));
        let answer = Request::post(url("/hello")).json(&7).await.expect("an answer");
        assert_eq!(answer.text(), "POST application/json 7");
        assert_eq!(Request::get(url("/missing")).await.expect("an answer").status, 404);
        assert_eq!(Request::get(url("/strange")).await.expect("an answer").status, 499);
        // Nobody listens at port 1.
        assert!(Request::get("http://127.0.0.1:1/").await.is_err());
        assert!(Request::get("not an address").await.is_err());
        assert!(noted().is_empty(), "nobody hears of a request that was stopped");
    }

    async fn sockets_and_streams() {
        println!("gtk: sockets and streams");
        let chat = socket_text(address().replace("http:", "ws:") + "/socket", |text| note(format!("text {text}")));
        until("the socket", || chat.is_open()).await;
        chat.send_text("zażółć\0!");
        until("the echo", || noted() == ["text zażółć\0!"]).await;
        let bytes =
            socket_bytes(address().replace("http:", "ws:") + "/socket", |bytes| note(format!("{}", bytes.len())));
        until("the other socket", || bytes.is_open()).await;
        // More than libsoup takes without being told.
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
        println!("gtk: a subscription");
        http::set_base_url(&address());
        let numbers = uxide::rpc::subscription(|| api::numbers(7), |number| note(format!("number {number}")));
        until("both numbers", || SEEN.with_borrow(|seen| seen.len() == 2)).await;
        assert_eq!(noted(), ["number 1", "number 2"]);
        assert!(numbers.error().is_none());
        http::set_base_url("");
    }

    async fn files() {
        println!("gtk: files");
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
        println!("gtk: storage, database, clipboard");
        storage::set("name", "Ada");
        assert_eq!(storage::get("name").as_deref(), Some("Ada"));
        let written = std::fs::read_to_string(data_dir().expect("a folder").join("storage.json")).expect("a file");
        assert!(written.contains("Ada"), "{written}");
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

        copy_to_clipboard("copied");
        let clipboard = gtk4::prelude::DisplayExt::clipboard(&gtk4::gdk::Display::default().expect("a screen"));
        assert_eq!(clipboard.read_text_future().await.expect("a text").as_deref(), Some("copied"));
    }

    fn formats() {
        println!("gtk: formats");
        let day = Date { year: 2026, month: 12, day: 25 };
        let plain = |text: String| text.replace(['\u{a0}', '\u{202f}'], " ");
        let write = || {
            let numbers = [format::number(12345.678), format::currency(12345.5, "EUR"), format::percent(0.42)];
            let others = [format::compact(21_700), format::date(day), format::date_as(day, format::DateStyle::Short)];
            numbers
                .into_iter()
                .chain(others)
                .chain([format::time(Time { hour: 17, minute: 5 })])
                .map(plain)
                .collect::<Vec<_>>()
        };
        assert_eq!(write(), ["12,345.678", "€12,345.50", "42%", "22K", "Dec 25, 2026", "12/25/26", "5:05 PM"]);
    }

    async fn secrets() {
        if std::env::var_os("UXIDE_KEYRING").is_none() {
            println!("gtk: no keyring, so secrets were not checked");
            return;
        }
        println!("gtk: secrets");
        assert_eq!(Secrets::get("token").await, None);
        Secrets::set("token", "first").run();
        Secrets::set("token", "zażółć").run();
        assert_eq!(Secrets::get("token").await.as_deref(), Some("zażółć"), "one after another");
        assert_eq!(Secrets::get("other").await, None);
        Secrets::remove("token").await;
        assert_eq!(Secrets::get("token").await, None);
    }

    // The server

    thread_local! {
        static SERVER: RefCell<Option<(soup::Server, String)>> = const { RefCell::new(None) };
    }

    fn address() -> String {
        SERVER.with_borrow(|server| server.as_ref().expect("the server runs").1.clone())
    }

    fn serve() {
        let server = soup::Server::builder().build();
        server.add_handler(None, |_, message, path, _| {
            let sent = message.request_headers();
            let header = |name: &str| sent.as_ref().and_then(|all| all.one(name)).unwrap_or_default();
            let body = message.request_body().and_then(|body| body.flatten()).map_or(Vec::new(), |body| body.to_vec());
            let mut status = 200;
            let (kind, answer) = match path {
                "/hello" => {
                    let method = message.method().unwrap_or_default();
                    let about = if method == "GET" { header("X-Name") } else { header("Content-Type") };
                    ("text/plain", format!("{method} {about} {}", String::from_utf8_lossy(&body)))
                }
                "/large" => ("text/plain", "x".repeat(1_000_000)),
                "/size" => ("text/plain", body.len().to_string()),
                "/rpc/numbers" => {
                    assert_eq!(message.method().unwrap_or_default(), "POST");
                    assert_eq!((header("Content-Type").as_str(), &body[..]), ("application/json", &br#"{"step":7}"#[..]));
                    let answer = match header("Last-Event-ID").as_str() {
                        "" => "event: start\nid: a-0\ndata: \n\nid: a-1\ndata: 1\n\n",
                        "a-1" => "id: a-2\ndata: 2\n\n",
                        _ => ": nothing new\n\n",
                    };
                    ("text/event-stream", answer.to_string())
                }
                "/dot.svg" => (
                    "image/svg+xml",
                    "<svg xmlns='http://www.w3.org/2000/svg' width='40' height='40'><rect width='40' height='40' fill='#008000'/></svg>"
                        .to_string(),
                ),
                "/strange" => {
                    status = 499;
                    ("text/plain", String::new())
                }
                _ => {
                    status = 404;
                    ("text/plain", String::new())
                }
            };
            if let Some(headers) = message.response_headers() {
                headers.append("X-Kind", "test");
            }
            message.set_status(status, None);
            message.set_response(Some(kind), soup::MemoryUse::Copy, answer.as_bytes());
        });
        server.add_websocket_handler(Some("/socket"), None, &[], |_, _, _, socket| {
            socket.set_max_incoming_payload_size(0);
            socket.connect_message(|socket, kind, data| {
                use glib::translate::ToGlibPtr as _;
                // SAFETY: the socket is open, and the data is what has just come over it.
                unsafe {
                    soup::ffi::soup_websocket_connection_send_message(
                        socket.to_glib_none().0,
                        kind,
                        data.to_glib_none().0,
                    );
                }
            });
            // Nobody else keeps it.
            let kept = RefCell::new(Some(socket.clone()));
            socket.connect_closed(move |_| drop(kept.take()));
        });
        server.listen_local(0, soup::ServerListenOptions::IPV4_ONLY).expect("a free port");
        let address = server.uris()[0].to_str().trim_end_matches('/').to_string();
        SERVER.set(Some((server, address)));
    }

    // Around it

    #[uxide::main(gtk)]
    fn start() {
        uxide::set_app("Elements", "dev.uxide.Elements", "1.0.0", 1, "");
        serve();
        uxide::launch(App);
        if std::env::args().any(|argument| argument == "--show") {
            ALL_CHECKED.set(true);
            return;
        }
        glib::timeout_add_seconds_local_once(50, || fail("this takes too long"));
        // A panic is shown in the window and does not end the program, which is right for an app
        // and wrong for a test.
        let usual = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| {
            usual(panic);
            fail("see above");
        }));
        spawn(async {
            sleep(300).await;
            check().await;
            ALL_CHECKED.set(true);
            gtk4::prelude::GtkWindowExt::close(&window());
        });
    }

    pub fn run() -> std::process::ExitCode {
        let ended = uxide::gtk::run(__uxide_main);
        if !ALL_CHECKED.get() {
            fail("the app ended before the checks did");
        }
        ended
    }

    fn fail(message: &str) -> ! {
        eprintln!("gtk: {message}");
        std::process::exit(1);
    }

    #[track_caller]
    fn until(what: &str, is_there: impl Fn() -> bool) -> impl Future<Output = ()> {
        let (what, at) = (what.to_string(), std::panic::Location::caller());
        async move {
            for _ in 0..150 {
                if is_there() {
                    return;
                }
                glib::timeout_future(std::time::Duration::from_millis(20)).await;
            }
            panic!("{at}: no sign of {what}; the windows show {:?}", texts());
        }
    }

    fn window() -> gtk4::Window {
        let windows = gtk4::Window::list_toplevels();
        let app = windows.into_iter().find(|window| window.is::<gtk4::ApplicationWindow>());
        app.and_then(|window| window.downcast().ok()).expect("the app has a window")
    }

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

    fn all<W: IsA<gtk4::Widget>>() -> Vec<W> {
        widgets().into_iter().filter_map(|widget| widget.downcast().ok()).collect()
    }

    fn words(widget: &gtk4::Widget) -> String {
        let label = widget.downcast_ref::<gtk4::Label>().map(|label| label.text());
        let button = || widget.downcast_ref::<gtk4::Button>().and_then(ButtonExt::label);
        label.or_else(button).map(String::from).unwrap_or_default()
    }

    fn find<W: IsA<gtk4::Widget>>(text: &str) -> Option<W> {
        widgets().into_iter().filter(|widget| words(widget) == text).find_map(|widget| widget.downcast().ok())
    }

    /// What the labels say that are really shown.
    fn texts() -> Vec<String> {
        let shown = widgets().into_iter().filter(|widget| widget.is_mapped() && is_inside(widget));
        shown.map(|widget| words(&widget)).filter(|text| !text.is_empty()).collect()
    }

    fn is_inside(widget: &gtk4::Widget) -> bool {
        // A menu has a surface of its own, which can be larger than the window.
        if widget.ancestor(gtk4::Popover::static_type()).is_some() {
            return true;
        }
        let Some(root) = widget.root() else { return false };
        let area = widget.compute_bounds(&root);
        let all = graphene::Rect::new(0.0, 0.0, root.width() as f32, root.height() as f32);
        // Something new has no place yet. In a list that is a row that waits for its turn.
        let is_new =
            |area: &graphene::Rect| area.width() == 0.0 && widget.ancestor(gtk4::ListView::static_type()).is_none();
        area.is_some_and(|area| is_new(&area) || area.width() > 0.0 && area.intersection(&all).is_some())
    }

    fn is_visible(text: &str) -> bool {
        texts().iter().any(|own| own == text)
    }

    /// Where the text stands in the window.
    fn area(text: &str) -> graphene::Rect {
        let label = find::<gtk4::Label>(text).unwrap_or_else(|| panic!("no {text:?} in {:?}", texts()));
        label.compute_bounds(&window()).expect("it is in the window")
    }

    fn click(text: &str) {
        let label = |button: &gtk4::Button| {
            let is_in = |label: &gtk4::Label| label.text() == text && label.is_ancestor(button);
            words(button.upcast_ref()) == text || all::<gtk4::Label>().iter().any(is_in)
        };
        // The innermost: an open menu is a part of its button.
        let button = all::<gtk4::Button>().into_iter().rfind(label);
        button.unwrap_or_else(|| panic!("there is no button {text:?} in {:?}", texts())).emit_clicked();
    }

    /// The color of a point of the window, as GTK draws it now.
    fn color_at(x: i32, y: i32) -> [u8; 3] {
        let window = window();
        thread_local! {
            // It has a picture only from the next frame on.
            static DRAWN: gtk4::WidgetPaintable = gtk4::WidgetPaintable::new(Some(&self::window()));
        }
        let drawn = DRAWN.with(Clone::clone);
        let snapshot = gtk4::Snapshot::new();
        gtk4::prelude::PaintableExt::snapshot(&drawn, &snapshot, window.width().into(), window.height().into());
        let node = gtk4::prelude::SnapshotExt::to_node(snapshot);
        let Some(node) = node else { return [1; 3] };
        let renderer = gtk4::prelude::NativeExt::renderer(&window).expect("the window is shown");
        let texture = gtk4::prelude::GskRendererExt::render_texture(&renderer, node, None);
        let width = gtk4::prelude::TextureExt::width(&texture) as usize;
        let mut pixels = vec![0; width * gtk4::prelude::TextureExt::height(&texture) as usize * 4];
        gtk4::prelude::TextureExtManual::download(&texture, &mut pixels, width * 4);
        let at = (y as usize * width + x as usize) * 4;
        // Stored as blue, green, red.
        [pixels[at + 2], pixels[at + 1], pixels[at]]
    }
}
