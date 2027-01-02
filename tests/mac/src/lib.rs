//! Uxide on a Mac, one step after another in a real window: layout, elements, screens, lists, the
//! network and modules. `scripts/mac.sh` builds and starts it; crates/uxide/tests/linux_app.rs is the
//! same for Linux. With `SHOW=1` the window is there to look at, and otherwise nobody sees it.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::OnceLock;

use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext, CGImage};
use uxide::ios::foundation::{NSArray, NSString};
use uxide::ios::objc2::rc::Retained;
use uxide::ios::objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use uxide::ios::objc2::{AnyThread, MainThreadMarker, Message, class, msg_send, sel};
use uxide::ios::uikit::*;
use uxide::on_cleanup;
use uxide::prelude::*;

thread_local! {
    static PAGE: Cell<Option<Signal<Page>>> = const { Cell::new(None) };
    static SEEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static BUILT: Cell<usize> = const { Cell::new(0) };
}

fn address() -> String {
    env("SERVER").expect("scripts/mac.sh starts a server")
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
    Moving,
    Notes,
}

#[component]
fn App() -> impl IntoView {
    let page = signal(Page::Start);
    PAGE.set(Some(page));
    ux! {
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
            Page::Moving => Moving {},
            Page::Notes => Notes {},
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
            Image { source: format!("{}/dot.png", address()), width: 40, height: 40, label: "A dot" }
            Text { font_size: 30, bold: true, "Large" }
            Text { "Small" }
        }
    }
}

#[native_module(mac)]
trait Printer {
    fn print(text: String, copies: u32) -> Result<usize, String>;
    fn pages() -> Events<u32>;
}

#[component]
fn Own() -> impl IntoView {
    let full = signal(0.25);
    let level = Native::new("Level").ios(move |mtm| {
        let bar = UIProgressView::new(mtm);
        let shown = bar.clone();
        effect(move || shown.setProgress(full.get() as f32));
        Retained::into_super(bar)
    });
    Printer::pages().each(|page| note(format!("page {page}")));
    ux! { View { { level } Button { on_click: move || full.set(0.75), "Fill" } } }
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
                IconButton { icon: icons::PLUS, label: "Add", on_click: || note("added") }
                Button {
                    menu:
                        [MenuItem::new("Rename", || note("renamed")), MenuItem::new("Gone", || {}).disabled(true)],
                    "More"
                }
            }
        }
    }
}

thread_local! {
    static FILM: Cell<Option<Player>> = const { Cell::new(None) };
    static WEB: Cell<Option<WebPage>> = const { Cell::new(None) };
    static AWAKE: Cell<Option<Signal<bool>>> = const { Cell::new(None) };
}

#[component]
fn Moving() -> impl IntoView {
    let file = |name: &str| format!("{}/files/{name}", address());
    let (film, page, awake) = (player(file("green.mp4")), web_page(), signal(true));
    FILM.set(Some(film));
    WEB.set(Some(page));
    AWAKE.set(Some(awake));
    film.on_end(|| note("the end"));
    keep_screen_on(awake);
    ux! {
        View {
            grow: 1,
            Text { "What moves" }
            Row {
                gap: 10,
                Image { source: asset("turns.gif"), width: 40, height: 40, label: "A GIF" }
                Image { source: file("turns.png"), width: 40, height: 40, label: "An APNG" }
                Spinner {}
                Icon { path: icons::HEART, size: 24 }
                Text { selectable: true, "To select" }
            }
            Video { player: film, controls: true, height: 120 }
            WebView {
                page: page,
                height: 100,
                html: "<script>addEventListener('uxide', event => uxide.post('heard ' + event.detail))</script>Hello",
                on_load: || note("loaded"),
                on_message: |text| note(text),
            }
            Layers {
                Canvas {
                    label: "A chart",
                    height: 60,
                    shapes: |size: Size| vec![Shape::bar(0, 0, size.width, 60).fill(Color::hex(0x00a000))],
                }
                View { padding: 10, Text { "On top" } }
            }
        }
    }
}

// The checks

async fn check() {
    window_itself().await;
    layout().await;
    fields().await;
    screens().await;
    tabs().await;
    lists().await;
    looks().await;
    own_parts().await;
    tools().await;
    moving().await;
    jobs().await;
    notes().await;
    network().await;
    sockets_and_streams().await;
    files().await;
    kept().await;
    formats();
    secrets().await;
}

async fn show(page: Page, text: &str) {
    println!("mac: {text}");
    PAGE.get().expect("the app runs").set(page);
    until(text, || is_visible(text)).await;
    sleep(50).await;
    picture(text);
    noted();
}

async fn window_itself() {
    println!("mac: the window");
    until("the window", || window().is_some()).await;
    let native = native_window();
    let least = || -> CGSize {
        // SAFETY: methods of NSWindow without arguments.
        unsafe {
            // As after every click and key, which nobody sends to a window that is not seen.
            let () = msg_send![&native, update];
            msg_send![&native, contentMinSize]
        }
    };
    // At the first start of an app, macOS 26 has the window a moment late.
    until("[mac] in uxide.toml", || least() == CGSize { width: 480.0, height: 360.0 }).await;
    // SAFETY: a method of NSWindow without arguments.
    let title: Retained<NSString> = unsafe { msg_send![&native, title] };
    let shown = window_size();
    assert_eq!(title.to_string(), "Uxide on a Mac");
    println!("mac: {shown:?}, text scale {}", text_scale());
    assert!(shown.width >= 480.0 && shown.height >= 360.0);
}

async fn layout() {
    show(Page::Layout, "one").await;
    let width = bounds(&window().expect("it is there")).size.width;
    let (one, two, three) = (area("one"), area("two"), area("three"));
    assert_eq!(one.origin.x, 20.0, "the padding");
    assert_eq!(two.origin.x, 80.0, "after a width of 50 and a gap of 10");
    assert_eq!(three.origin.x, width - 80.0, "`grow` leaves only what the others need");
    let right = area("right");
    assert!((right.origin.x + right.size.width - (width - 20.0)).abs() < 1.0, "{right:?}");
    let middle = area("middle");
    assert!((middle.origin.x + middle.size.width / 2.0 - width / 2.0).abs() < 1.0, "{middle:?}");
    let long = area(&long_text());
    assert!(long.size.height > one.size.height * 1.9, "a long text goes into more lines: {long:?}");

    let rows = || texts().into_iter().filter(|text| text.starts_with("row ")).collect::<Vec<_>>();
    let kept = label("row b");
    click("Insert");
    until("the new row", || rows() == ["row a", "row b", "row c"]).await;
    assert_eq!(label("row b"), kept, "a row that stays is not built again");
    click("Remove");
    assert_eq!(rows(), ["row a", "row c"]);
    assert!(!is_visible("is open"));
    click("Toggle");
    until("a text of an `if`", || is_visible("is open")).await;
    until("space for it", || area("row a").origin.y > area("is open").origin.y).await;
    click("Toggle");
    assert!(!is_visible("is open"));
}

async fn fields() {
    show(Page::Fields, "Hello, !").await;
    let field = all::<UITextField>().into_iter().next().expect("a text field");
    field.setText(Some(&NSString::from_str("Grace")));
    field.sendActionsForControlEvents(UIControlEvents::EditingChanged);
    assert!(is_visible("Hello, Grace!"));
    click("Fill in");
    assert_eq!(field.text().map(|text| text.to_string()).as_deref(), Some("Ada"));
    field.sendActionsForControlEvents(UIControlEvents::EditingDidEndOnExit);
    assert_eq!(noted(), ["sent Ada"]);

    let switch = &all::<UISwitch>()[0];
    assert!(bounds(switch).size.width > bounds(switch).size.height * 1.3, "it is a switch and no box to tick");
    switch.setOn(true);
    switch.sendActionsForControlEvents(UIControlEvents::ValueChanged);
    assert!(is_visible("Switch: true"));
    click("Agree");
    assert!(is_visible("Checkbox: true"));
    let slider = &all::<UISlider>()[0];
    slider.setValue(slider.minimumValue() + (slider.maximumValue() - slider.minimumValue()) * 0.52);
    slider.sendActionsForControlEvents(UIControlEvents::ValueChanged);
    until("the next step", || is_visible("Slider: 50")).await;
    let segments = &all::<UISegmentedControl>()[0];
    segments.setSelectedSegmentIndex(1);
    segments.sendActionsForControlEvents(UIControlEvents::ValueChanged);
    until("the speed", || is_visible("Segments: 2")).await;
    click("Paid");
    until("the plan", || is_visible("Radio: 2")).await;
    noted();

    let names = menu_titles();
    assert!(names.contains(&"Save".to_string()), "a shortcut stands in the menu bar: {names:?}");
    press_menu("Save");
    until("what the menu does", || noted() == ["saved"]).await;
}

async fn screens() {
    show(Page::Screens, "Open").await;
    sleep(500).await;
    // UIKit puts the bar of a `Stack` into the title bar, where other programs have it.
    let bar = || {
        // SAFETY: methods of NSWindow, NSToolbar and its items without arguments.
        unsafe {
            let native = native_window();
            let title: Retained<NSString> = msg_send![&native, title];
            let toolbar: Option<Retained<AnyObject>> = msg_send![&native, toolbar];
            let items: Option<Retained<NSArray>> = toolbar.map(|toolbar| msg_send![&toolbar, visibleItems]);
            let has_back = items.iter().flatten().any(|item| {
                let name: Retained<NSString> = msg_send![&*item, itemIdentifier];
                name.to_string().contains("BackButton")
            });
            (title.to_string(), has_back)
        }
    };
    until("the title", || bar() == ("Home".to_string(), false)).await;
    click("Open");
    until("the pushed screen", || is_visible("The details")).await;
    sleep(800).await;
    assert_eq!(bar(), ("Details".to_string(), true));
    picture("a pushed screen");
    click("Go back");
    until("the first screen", || is_visible("Settings") && noted() == ["details are gone"]).await;
    sleep(800).await;
    picture("back at the first screen");
    click("Open");
    until("the pushed screen", || is_visible("The details")).await;
    sleep(500).await;
    press_key("[", 33, true);
    until("the way back with the keyboard", || noted() == ["details are gone"]).await;
    sleep(500).await;

    click("Settings");
    until("the sheet", || is_visible("The settings")).await;
    sleep(500).await;
    picture("a sheet");
    click("Close them");
    until("the end of the sheet", || noted() == ["settings are gone"]).await;
    sleep(500).await;
    click("Settings");
    until("the sheet", || is_visible("The settings")).await;
    sleep(500).await;
    press_key("\u{1b}", 53, false);
    until("the end of the sheet by Escape", || noted() == ["settings are gone"]).await;
    sleep(500).await;

    click("Delete it");
    until("the dialog", || alert().is_some()).await;
    sleep(300).await;
    let dialog = alert().expect("it is open");
    assert_eq!(dialog.message().map(|text| text.to_string()).as_deref(), Some("For ever."));
    answer_alert(&dialog, "OK");
    until("the answer", || noted() == ["deleted"]).await;
    sleep(500).await;

    click("When?");
    until("the calendar", || !all::<UIDatePicker>().is_empty()).await;
    sleep(300).await;
    picture("a calendar");
    let root = window().and_then(|window| window.rootViewController()).expect("it has one");
    root.dismissViewControllerAnimated_completion(false, None);
    until("no calendar", || all::<UIDatePicker>().is_empty()).await;
}

async fn tabs() {
    show(Page::Tabs, "No mail").await;
    assert!(!is_visible("Nothing saved"));
    fn tabs_in(controller: &UIViewController) -> Option<Retained<UITabBarController>> {
        let own = controller.retain().downcast::<UITabBarController>().ok();
        own.or_else(|| controller.childViewControllers().iter().find_map(|child| tabs_in(&child)))
    }
    let root = window().and_then(|window| window.rootViewController()).expect("it has one");
    tabs_in(&root).expect("the tabs").setSelectedIndex(1);
    until("the other tab", || is_visible("Nothing saved") && !is_visible("No mail")).await;
}

async fn lists() {
    show(Page::Lists, "Row 0").await;
    let shown = texts().iter().filter(|text| text.starts_with("Row ")).count();
    assert!((5..60).contains(&shown), "rows have their height, so {shown} do not fit into the window");
    let table = &all::<UITableView>()[0];
    assert_eq!(table.numberOfRowsInSection(0), 10_000);
    let path = |row| uxide::ios::foundation::NSIndexPath::indexPathForRow_inSection(row, 0);
    // SAFETY: the delegate of a `List` has this method.
    unsafe {
        let delegate: Retained<AnyObject> = msg_send![table, delegate];
        let () = msg_send![&delegate, tableView: &**table, didSelectRowAtIndexPath: &*path(3)];
    }
    assert_eq!(noted(), ["selected 3"]);
    table.scrollToRowAtIndexPath_atScrollPosition_animated(&path(5000), UITableViewScrollPosition::Top, false);
    until("a row in the middle", || is_visible("Row 5000") && !is_visible("Row 0")).await;
    click("Shorten");
    assert!(BUILT.get() < 1000, "only rows near the visible ones are built, not {}", BUILT.get());
    until("a short list", || is_visible("Row 2") && !is_visible("Row 3")).await;
}

async fn looks() {
    show(Page::Looks, "Large").await;
    assert!(area("Large").size.height > area("Small").size.height * 1.4);
    let red = all::<UIView>().into_iter().find(|view| {
        let size = bounds(view).size;
        size.width == 100.0 && size.height == 40.0
    });
    let red = middle_of(&red.expect("the red one"));
    assert!(is_near(color_at(red), [255, 0, 0]), "{:?}", color_at(red));
    click("Bigger");
    let blue = CGPoint::new(250.0, red.y + 60.0);
    until("the last frame", || is_near(color_at(blue), [0, 0, 255])).await;
    let dot = CGPoint::new(60.0, red.y + 120.0);
    until("the picture", || is_near(color_at(dot), [0, 128, 0])).await;
}

async fn own_parts() {
    println!("mac: a module and a view of the app");
    noted();
    PAGE.get().expect("the app runs").set(Page::Own);
    until("the events of a module", || SEEN.with_borrow(Vec::len) == 2).await;
    assert_eq!(noted(), ["page 1", "page 2"]);
    let bar = &all::<UIProgressView>()[0];
    assert_eq!(bar.progress(), 0.25);
    click("Fill");
    assert_eq!(bar.progress(), 0.75);
    assert_eq!(Printer::print("abc", 2).await, Ok(6));
    assert_eq!(Printer::print("", 2).await, Err("nothing to print".to_string()));
}

async fn tools() {
    show(Page::Tools, "First area").await;
    let line = "zażółć bold end";
    assert_eq!(area(line).origin.x, 209.0, "the first area, and the line with its space");
    let shown = label(line).expect("it is there").attributedText().expect("it has looks");
    let font_at = |at: usize| {
        // SAFETY: the place is inside of the text, and nobody wants to know how far the look goes.
        let font: Retained<UIFont> = unsafe {
            msg_send![&shown, attribute: NSFontAttributeName, atIndex: at, effectiveRange: std::ptr::null_mut::<uxide::ios::foundation::NSRange>()]
        };
        // SAFETY: a property of a font.
        unsafe { font.fontName() }.to_string()
    };
    assert_ne!(font_at(0), font_at(8), "one part is bold");
    assert_eq!(font_at(0), font_at(13));
    let has_tip = all::<UIView>().into_iter().any(|view| {
        view.interactions().iter().any(|one| {
            let one: &AnyObject = one.as_ref();
            one.downcast_ref::<UIToolTipInteraction>()
                .and_then(|tip| tip.defaultToolTip())
                .is_some_and(|tip| tip.to_string() == "Add")
        })
    });
    assert!(has_tip, "a button without words says at the pointer what it does");
    let more = all::<UIButton>().into_iter().find(|button| button.menu().is_some()).expect("a button with a menu");
    let menu = more.menu().expect("it has one");
    let titles: Vec<_> = menu.children().iter().map(|entry| entry.title().to_string()).collect();
    assert_eq!(titles, ["Rename", "Gone"]);
}

async fn moving() {
    show(Page::Moving, "What moves").await;
    let named = |name: &str| {
        let mut all = all::<UIImageView>().into_iter();
        let view = all.find(|view| view.accessibilityLabel(mtm()).is_some_and(|label| label.to_string() == name));
        middle_of(&view.unwrap_or_else(|| panic!("no picture is called {name:?}")))
    };
    // Who has asked the system for less motion sees only the first picture, and the computers of
    // GitHub have.
    let stands_still = UIAccessibilityIsReduceMotionEnabled();
    println!("mac: less motion {stands_still}");
    assert_eq!(reduced_motion(), stands_still);
    for name in ["A GIF", "An APNG"] {
        until(&format!("{name} in red"), || is_near(color_at(named(name)), [255, 0, 0])).await;
        if !stands_still {
            until(&format!("{name} in blue"), || is_near(color_at(named(name)), [0, 0, 255])).await;
        }
    }
    let film = FILM.get().expect("it is there");
    until("the length of the film", || film.duration().is_some_and(|all| (2.5..3.5).contains(&all))).await;
    film.play();
    until("a film that plays", || film.is_playing() && film.position() > 0.2).await;
    film.pause();
    until("a film that waits", || !film.is_playing()).await;
    film.seek(2.7);
    film.play();
    until("the page and the end of the film", || {
        let seen = SEEN.with_borrow(Clone::clone);
        ["loaded", "the end"].iter().all(|what| seen.iter().any(|own| own == what))
    })
    .await;
    noted();
    read_asset("turns.png", |file| note(format!("{:?}", file.map(|bytes| bytes.len()))));
    until("a file of the app", || noted() == ["Ok(502)"]).await;
    WEB.get().expect("it is there").post("zażółć");
    until("the answer of the page", || noted() == ["heard zażółć"]).await;
    // Whether the screen stays on only the system knows: `pmset -g assertions` names the app.
    AWAKE.get().expect("it is there").set(false);
    let chosen = all::<UITextView>().into_iter().find(|view| view.text().to_string() == "To select");
    assert!(chosen.expect("a text that can be selected").isSelectable());
    assert!(is_near(color_at(CGPoint::new(400.0, area("On top").origin.y)), [0, 160, 0]), "a chart behind a text");
    picture("what moves");
}

async fn jobs() {
    println!("mac: a long computation");
    fn sum(job: &Job<u32>, all: Vec<u64>) -> (u64, bool) {
        job.report(100);
        (all.iter().sum(), MainThreadMarker::new().is_some())
    }
    let done = background_job(sum, vec![1, 2, 3]).on_report(|now| note(format!("{now}%"))).await;
    assert_eq!(done, Some((6, false)), "on a thread of its own");
    assert_eq!(noted(), ["100%"]);
    fn endless(job: &Job<()>, (): ()) {
        while !job.is_cancelled() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    let job = background_job(endless, ());
    let stopper = job.stopper();
    spawn(async move {
        sleep(100).await;
        stopper.stop();
    });
    job.await;
}

async fn notes() {
    show(Page::Notes, "Open or close").await;
    let native = native_window();
    let title = || {
        // SAFETY: a method of NSWindow without arguments.
        let title: Retained<NSString> = unsafe { msg_send![&native, title] };
        title.to_string()
    };
    until("the title", || title() == "Closed").await;
    click("Open or close");
    until("the other title", || title() == "Open").await;
    sleep(100).await;
    picture("a long note");
    let height = bounds(&window().expect("it is there")).size.height;
    until("what an `if` has just shown", || is_near(color_at(CGPoint::new(20.0, height - 10.0)), [0, 255, 0])).await;
    let field = &all::<UITextView>()[0];
    assert!(bounds(field).size.height < height, "a field with `grow` scrolls and does not grow");
    assert!(field.contentSize().height > height, "{:?}", field.contentSize());
    let nobody: Option<&AnyObject> = None;
    // SAFETY: methods of NSWindow and NSApplication that take the sender, or nothing.
    unsafe {
        let () = msg_send![&native, performClose: nobody];
        assert_eq!(noted(), ["asked"], "the app has kept its window open");
        let () = msg_send![&application(), terminate: nobody];
    }
    assert_eq!(noted(), ["asked"], "⌘Q asks too");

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
    Folders::rename(chosen.clone(), "a.md", "A.md").await.expect("only the case is another one");
    Folders::rename(chosen.clone(), "A.md", "d.md").await.expect("it is renamed");
    assert_eq!(Folders::read(chosen.clone(), "d.md").await.expect("it is there").0, "zażółć".as_bytes());
    until("the changes", || noted().contains(&"changed".to_string())).await;
    std::fs::remove_dir_all(folder).expect("it can go");
    // It would not let the window close.
    PAGE.get().expect("the app runs").set(Page::Start);
}

async fn network() {
    println!("mac: requests");
    noted();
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
    assert!(noted().is_empty(), "nobody hears of a request that was stopped");
}

async fn sockets_and_streams() {
    println!("mac: sockets");
    let place = address().replace("http:", "ws:") + "/socket";
    let chat = socket_text(place.clone(), |text| note(format!("text {text}")));
    until("the socket", || chat.is_open()).await;
    chat.send_text("zażółć!");
    until("the echo", || noted() == ["text zażółć!"]).await;
    let bytes = socket_bytes(place, |bytes| note(format!("{}", bytes.len())));
    until("the other socket", || bytes.is_open()).await;
    bytes.send_bytes(vec![7; 300_000]);
    until("the bytes", || noted() == ["300000"]).await;
}

async fn files() {
    println!("mac: files");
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
    let read = Rc::new(Cell::new(0));
    let own = read.clone();
    file.read(move |contents| own.set(contents.expect("the file is there").len()));
    until("its contents", || read.get() == 1_000_000).await;
    let sent = Rc::new(RefCell::new(None));
    let own = sent.clone();
    Request::post(format!("{}/size", address())).upload(&file, |_| {}, move |answer| drop(own.replace(Some(answer))));
    until("the answer", || sent.borrow().is_some()).await;
    assert_eq!(sent.take().expect("it is there").expect("without an error").text(), "1000000");
}

async fn kept() {
    println!("mac: storage and database");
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
}

fn formats() {
    println!("mac: formats");
    let day = Date { year: 2026, month: 12, day: 25 };
    let all = [format::number(12345.678), format::currency(12345.5, "EUR"), format::date(day)];
    println!("mac: {all:?}");
    assert!(all.iter().all(|text| !text.is_empty()));
}

async fn secrets() {
    println!(
        "mac: a camera to take photos with: {}",
        UIImagePickerController::isSourceTypeAvailable(UIImagePickerControllerSourceType::Camera, mtm())
    );
    println!("mac: secrets");
    Secrets::set("token", "zażółć").run();
    assert_eq!(Secrets::get("token").await.as_deref(), Some("zażółć"));
    Secrets::remove("token").await;
    assert_eq!(Secrets::get("token").await, None);
}

// Around it

#[uxide::main(mac)]
fn main() {
    uxide::launch(App);
    if env("SHOW").is_some() {
        return;
    }
    hide_windows();
    after(80_000, || fail("this takes too long"));
    // A panic is shown in the window and does not end the program, which is right for an app and
    // wrong for a test.
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        usual(panic);
        fail("see above");
    }));
    spawn(async {
        sleep(300).await;
        check().await;
        // With something open that has a title and wants to be asked: the end must not trip over it.
        PAGE.get().expect("the app runs").set(Page::Notes);
        sleep(300).await;
        println!("mac: all checked");
        // The window is the app: with it the program ends, and with 0.
        let nobody: Option<&AnyObject> = None;
        // SAFETY: a method of NSWindow that takes the sender, or nothing.
        unsafe {
            let () = msg_send![&native_window(), performClose: nobody];
        }
        sleep(5000).await;
        fail("the program goes on without its window");
    });
}

fn fail(message: &str) -> ! {
    eprintln!("mac: {message}");
    // Not from inside of the panic, which may hold what the picture needs.
    if MainThreadMarker::new().is_some() && !std::thread::panicking() {
        picture("failed");
    }
    std::process::exit(1);
}

#[track_caller]
fn until(what: &str, is_there: impl Fn() -> bool) -> impl Future<Output = ()> {
    let (what, at) = (what.to_string(), std::panic::Location::caller());
    async move {
        for _ in 0..200 {
            if is_there() {
                return;
            }
            sleep(20).await;
        }
        panic!("{at}: no sign of {what}; the windows show {:?}", texts());
    }
}

fn mtm() -> MainThreadMarker {
    MainThreadMarker::new().expect("the test runs on the main thread")
}

fn application() -> Retained<AnyObject> {
    // SAFETY: a class method without arguments.
    unsafe { msg_send![class!(NSApplication), sharedApplication] }
}

fn native_window() -> Retained<AnyObject> {
    // SAFETY: methods of NSApplication and NSWindow without arguments.
    unsafe {
        let all: Retained<NSArray> = msg_send![&application(), windows];
        let found = all.iter().find(|window| {
            let is_main: Bool = msg_send![&**window, canBecomeMainWindow];
            is_main.as_bool()
        });
        found.expect("AppKit has a window")
    }
}

/// Nobody should see the windows of a test, which would get in the way. They are transparent, and
/// UIKit draws into them all the same.
fn hide_windows() {
    unsafe extern "C-unwind" fn to_front(this: NonNull<AnyObject>, _: Sel, _: *mut AnyObject) {
        // SAFETY: `this` is a window. Behind all others it is shown without becoming active.
        unsafe {
            let window = this.as_ref();
            let () = msg_send![window, setAlphaValue: 0.0_f64];
            let () = msg_send![window, setIgnoresMouseEvents: Bool::YES];
            let () = msg_send![window, orderBack: std::ptr::null::<AnyObject>()];
        }
    }
    type Fade = unsafe extern "C-unwind" fn(NonNull<AnyObject>, Sel, f64);
    type Beside = unsafe extern "C-unwind" fn(NonNull<AnyObject>, Sel, isize, isize);
    static FADE: OnceLock<Fade> = OnceLock::new();
    static BESIDE: OnceLock<Beside> = OnceLock::new();
    // Sheets and dialogs fade in, and are not shown by the methods above.
    unsafe extern "C-unwind" fn fade(this: NonNull<AnyObject>, name: Sel, _: f64) {
        // SAFETY: the method that this one stands for, with its arguments.
        unsafe { FADE.get().expect("it is kept")(this, name, 0.0) }
    }
    unsafe extern "C-unwind" fn beside(this: NonNull<AnyObject>, name: Sel, how: isize, other: isize) {
        // SAFETY: as above.
        unsafe {
            fade(this, sel!(setAlphaValue:), 0.0);
            BESIDE.get().expect("it is kept")(this, name, how, other);
        }
    }
    // SAFETY: both methods have these signatures.
    unsafe {
        let (alpha, order) = (sel!(setAlphaValue:), sel!(orderWindow:relativeTo:));
        let method = |name| class!(NSWindow).instance_method(name).expect("AppKit has it");
        let _ = FADE.set(std::mem::transmute::<Imp, Fade>(method(alpha).implementation()));
        let _ = BESIDE.set(std::mem::transmute::<Imp, Beside>(method(order).implementation()));
        method(alpha).set_implementation(std::mem::transmute::<Fade, Imp>(fade));
        method(order).set_implementation(std::mem::transmute::<Beside, Imp>(beside));
    }
    let class: *const AnyClass = class!(NSWindow);
    type Order = unsafe extern "C-unwind" fn(NonNull<AnyObject>, Sel, *mut AnyObject);
    for name in [sel!(makeKeyAndOrderFront:), sel!(orderFront:)] {
        // SAFETY: the new method has the signature of the old one.
        unsafe {
            let own = std::mem::transmute::<Order, Imp>(to_front);
            uxide::ios::objc2::ffi::class_replaceMethod(class.cast_mut(), name, own, c"v@:@".as_ptr());
        }
    }
}

fn windows() -> Vec<Retained<UIWindow>> {
    let scenes = UIApplication::sharedApplication(mtm()).connectedScenes();
    let scenes = scenes.iter().filter_map(|scene| scene.downcast::<UIWindowScene>().ok());
    let mut all: Vec<_> =
        scenes.flat_map(|scene| scene.windows().to_vec()).filter(|window| !window.isHidden()).collect();
    // A sheet is in a window that the scene does not name.
    let mut top = all.first().and_then(|window| window.rootViewController());
    while let Some(next) = top.and_then(|top| top.presentedViewController()) {
        let own = next.viewIfLoaded().and_then(|view| view.window());
        all.extend(own.filter(|own| !all.contains(own)));
        top = Some(next);
    }
    all
}

fn window() -> Option<Retained<UIWindow>> {
    windows().into_iter().next()
}

fn collect(view: &UIView, found: &mut Vec<Retained<UIView>>) {
    if view.isHidden() || view.alpha() == 0.0 {
        return;
    }
    found.push(view.retain());
    view.subviews().iter().for_each(|inner| collect(&inner, found));
}

fn views() -> Vec<Retained<UIView>> {
    let mut found = Vec::new();
    windows().iter().for_each(|window| collect(window, &mut found));
    found
}

fn all<V: uxide::ios::objc2::DowncastTarget>() -> Vec<Retained<V>> {
    views().into_iter().filter_map(|view| view.downcast::<V>().ok()).collect()
}

fn words(view: &UIView) -> Option<String> {
    let label = view.downcast_ref::<UILabel>().and_then(|label| label.text());
    label.map(|text| text.to_string()).filter(|text| !text.is_empty())
}

/// What the labels say that are really shown.
fn texts() -> Vec<String> {
    let shown = views().into_iter().filter(|view| {
        let Some(window) = view.window() else { return false };
        let place = view.convertRect_toView(bounds(view), Some(&window));
        let space = bounds(&window).size;
        place.origin.x < space.width
            && place.origin.y < space.height
            && place.origin.x + place.size.width > 0.0
            && place.origin.y + place.size.height > 0.0
    });
    let labels = shown.filter_map(|view| words(&view));
    // UIKit draws the titles of its own buttons without a label on a Mac.
    let buttons = all::<UIButton>().into_iter().filter_map(|button| button.currentTitle()).map(|text| text.to_string());
    labels.chain(buttons).collect()
}

fn is_visible(text: &str) -> bool {
    texts().iter().any(|own| own == text)
}

fn label(text: &str) -> Option<Retained<UILabel>> {
    all::<UILabel>().into_iter().find(|label| words(label).as_deref() == Some(text))
}

/// Where the text stands in the window.
fn area(text: &str) -> CGRect {
    let label = label(text).unwrap_or_else(|| panic!("no {text:?} in {:?}", texts()));
    label.convertRect_toView(bounds(&label), None)
}

fn bounds(view: &UIView) -> CGRect {
    // Two traits of UIKit have a method of this name too.
    UICoordinateSpace::bounds(view)
}

fn middle_of(view: &UIView) -> CGPoint {
    let CGRect { origin, size } = view.convertRect_toView(bounds(view), None);
    CGPoint::new(origin.x + size.width / 2.0, origin.y + size.height / 2.0)
}

fn click(text: &str) {
    let says = |button: &Retained<UIButton>| {
        let inside =
            || all::<UILabel>().iter().find(|label| label.isDescendantOfView(button)).and_then(|label| words(label));
        let title = button.currentTitle().map(|title| title.to_string()).or_else(inside);
        let spoken = || button.accessibilityLabel(mtm()).map(|label| label.to_string());
        title.or_else(spoken).as_deref() == Some(text)
    };
    let button = all::<UIButton>().into_iter().rfind(says);
    let button = button.unwrap_or_else(|| panic!("there is no button {text:?} in {:?}", texts()));
    button.sendActionsForControlEvents(UIControlEvents::TouchUpInside);
}

/// The dialog on top.
fn alert() -> Option<Retained<UIAlertController>> {
    let mut top = window()?.rootViewController()?;
    while let Some(next) = top.presentedViewController() {
        top = next;
    }
    top.downcast::<UIAlertController>().ok()
}

/// Does what a click on the button does. AppKit shows the dialog, in a window of its own.
fn answer_alert(dialog: &UIAlertController, title: &str) {
    let action = dialog.actions().iter().find(|action| action.title().is_some_and(|own| own.to_string() == title));
    let action = action.expect("the dialog has this button");
    // SAFETY: UIKit's own way to end a dialog with one of its buttons, only for this test.
    unsafe {
        let () = msg_send![dialog, _dismissWithAction: &*action];
    }
}

/// The entries of the menu bar.
fn menu_entries() -> Vec<Retained<AnyObject>> {
    fn collect(menu: &AnyObject, found: &mut Vec<Retained<AnyObject>>) {
        // SAFETY: methods of NSMenu and NSMenuItem without arguments.
        unsafe {
            let () = msg_send![menu, update];
            let entries: Retained<NSArray> = msg_send![menu, itemArray];
            for entry in entries.iter() {
                let inner: Option<Retained<AnyObject>> = msg_send![&*entry, submenu];
                found.push(entry);
                if let Some(inner) = inner {
                    collect(&inner, found);
                }
            }
        }
    }
    let mut found = Vec::new();
    // SAFETY: a method of NSApplication without arguments.
    let bar: Option<Retained<AnyObject>> = unsafe { msg_send![&application(), mainMenu] };
    if let Some(bar) = bar {
        collect(&bar, &mut found);
    }
    found
}

fn title_of(entry: &AnyObject) -> String {
    // SAFETY: a method of NSMenuItem without arguments.
    let title: Retained<NSString> = unsafe { msg_send![entry, title] };
    title.to_string()
}

fn menu_titles() -> Vec<String> {
    menu_entries().iter().map(|entry| title_of(entry)).collect()
}

fn press_menu(title: &str) {
    let entry = menu_entries().into_iter().find(|entry| title_of(entry) == title).expect("it is in the menu");
    // SAFETY: methods of NSMenuItem and NSMenu.
    unsafe {
        let menu: Retained<AnyObject> = msg_send![&entry, menu];
        let at: isize = msg_send![&menu, indexOfItem: &*entry];
        let () = msg_send![&menu, performActionForItemAtIndex: at];
    }
}

/// Presses a key as the keyboard does, by its sign and its place.
fn press_key(sign: &str, code: u16, command: bool) {
    const KEY_DOWN: usize = 10;
    const COMMAND: usize = 1 << 20;
    let sign = NSString::from_str(sign);
    // SAFETY: a class method of NSEvent with these arguments, and one of NSApplication.
    unsafe {
        let number: isize = msg_send![&native_window(), windowNumber];
        let event: Retained<AnyObject> = msg_send![
            class!(NSEvent), keyEventWithType: KEY_DOWN, location: CGPoint::new(0.0, 0.0),
            modifierFlags: if command { COMMAND } else { 0 }, timestamp: 0.0_f64, windowNumber: number,
            context: std::ptr::null::<AnyObject>(), characters: &*sign, charactersIgnoringModifiers: &*sign,
            isARepeat: Bool::NO, keyCode: code
        ];
        let () = msg_send![&application(), postEvent: &*event, atStart: Bool::NO];
    }
}

fn drawn() -> Option<Retained<UIImage>> {
    let window = window()?;
    let renderer = UIGraphicsImageRenderer::initWithBounds(UIGraphicsImageRenderer::alloc(), bounds(&window));
    let draw = block2::RcBlock::new(move |_: NonNull<UIGraphicsImageRendererContext>| {
        for window in windows() {
            window.drawViewHierarchyInRect_afterScreenUpdates(bounds(&window), true);
        }
    });
    // SAFETY: `draw` is a valid block, called before this returns.
    Some(unsafe { renderer.imageWithActions(block2::RcBlock::as_ptr(&draw)) })
}

/// Keeps what the window shows, to look at.
fn picture(name: &str) {
    use std::io::Write;
    // The sandbox lets the app write only where nobody else may look, so the server keeps it.
    let Some(png) = drawn().and_then(|image| image.png_representation()) else { return };
    let server = address();
    let place = server.trim_start_matches("http://");
    let name = name.replace(['/', ' ', ',', '!'], "-");
    let png = png.to_vec();
    if let Ok(mut connection) = std::net::TcpStream::connect(place) {
        let head = format!(
            "POST /picture/{name} HTTP/1.1\r\nHost: {place}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            png.len()
        );
        let _ = connection.write_all(head.as_bytes()).and_then(|()| connection.write_all(&png));
        // Until it has them: the app may end now.
        let _ = std::io::Read::read_to_end(&mut connection, &mut Vec::new());
    }
}

fn pixel(image: &UIImage, place: CGPoint) -> [u8; 3] {
    let mut color = [0_u8; 4];
    // SAFETY: a property of a picture.
    let image = unsafe { image.CGImage() }.expect("it is drawn");
    // SAFETY: a context for one pixel over these four bytes, which live longer than it does.
    unsafe {
        let space = CGColorSpace::new_device_rgb();
        let context = CGBitmapContextCreate(color.as_mut_ptr().cast(), 1, 1, 8, 4, space.as_deref(), 1);
        let scale = CGImage::width(Some(&image)) as f64 / bounds(&window().expect("it is there")).size.width;
        let (width, height) = (CGImage::width(Some(&image)) as f64, CGImage::height(Some(&image)) as f64);
        // Counted from below.
        let corner = CGPoint::new(-place.x * scale, place.y * scale - height + 1.0);
        CGContext::draw_image(context.as_deref(), CGRect::new(corner, CGSize::new(width, height)), Some(&image));
    }
    [color[0], color[1], color[2]]
}

/// The color of a point of the window.
fn color_at(place: CGPoint) -> [u8; 3] {
    drawn().map_or([1; 3], |image| pixel(&image, place))
}

fn is_near(color: [u8; 3], wanted: [u8; 3]) -> bool {
    // Screens have more colors than sRGB, and the numbers are turned from one into the other.
    color.iter().zip(wanted).all(|(own, wanted)| own.abs_diff(wanted) < 40)
}
