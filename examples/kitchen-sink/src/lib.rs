//! Everything that Uxide can do, each thing on a card of its own: what it is, a way to try it, and two
//! buttons to say how it went. The names are those of the table of what works where, so the report says what
//! to write into it.

use uxide::prelude::*;

pub mod api;

mod checks;
mod data;
mod device;
mod input;
mod looks;
mod media;
mod notices;
mod screens;
mod server;

use checks::{Answers, answers, report};
use data::Kept;
use device::Phone;
use input::Input;
use looks::Looks;
use media::Films;
use notices::Notices;
use screens::Screens;
use server::Server;

/// What the report says about the device.
#[native_module(ios, android, web, mac)]
trait Device {
    fn about() -> String;
    fn origin() -> String;
}

/// What every screen may ask for.
#[derive(Clone, Copy)]
struct About {
    device: Signal<String>,
    /// The address of the page in a browser, and nothing elsewhere.
    origin: Signal<String>,
}

#[derive(Route, Clone, Copy, PartialEq)]
enum Page {
    #[route("/")]
    Home,
    #[route("/section/{id}")]
    Section { id: u32 },
}

/// The one icon that Uxide does not bring, as a path of SVG.
const GLOBE: &str = "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18M3 12h18M12 3c5 5 5 13 0 18M12 3c-5 5-5 13 0 18";

struct Section {
    title: &'static str,
    about: &'static str,
    icon: &'static str,
    rows: &'static [&'static str],
}

const SECTIONS: [Section; 8] = [
    Section { title: "Looks", about: "Texts, pictures, drawings, colors", icon: icons::IMAGE, rows: looks::ROWS },
    Section { title: "Input", about: "Buttons, fields, forms, keys", icon: icons::EDIT, rows: input::ROWS },
    Section { title: "Screens", about: "Lists, tabs, sheets, languages", icon: icons::LIST, rows: screens::ROWS },
    Section { title: "Media", about: "Films, sound, the camera", icon: icons::CAMERA, rows: media::ROWS },
    Section {
        title: "Device",
        about: "Place, people, a finger, the screen",
        icon: icons::SETTINGS,
        rows: device::ROWS,
    },
    Section { title: "Data", about: "Secrets, databases, files", icon: icons::FILE, rows: data::ROWS },
    Section { title: "Notices", about: "Notifications, messages, calls", icon: icons::BELL, rows: notices::ROWS },
    Section { title: "Server", about: "Requests, rpc, sockets, signing in", icon: GLOBE, rows: server::ROWS },
];

fn open(id: u32) {
    let Some(section) = SECTIONS.get(id as usize) else { return };
    push(section.title, move || ux! { Cards { id: id } });
}

#[component]
fn App() -> impl IntoView {
    let about = About { device: signal(std::env::consts::OS.to_string()), origin: signal(String::new()) };
    provide_context(about);
    let answers = answers();
    provide_context(answers);
    Device::about().or(|| std::env::consts::OS.into()).then(move |text| about.device.set(text));
    Device::origin().or(String::new).then(move |text| about.origin.set(text));
    data::watch();
    notices::watch();
    screens::hold_the_splash();
    routes(
        || Page::Home,
        |page| match page {
            Page::Home => {}
            Page::Section { id } => open(id),
        },
    );
    ux! { Stack { title: "Kitchen sink", Home {} } }
}

#[component]
fn Home() -> impl IntoView {
    let answers = use_context::<Answers>();
    let all: usize = SECTIONS.iter().map(|section| section.rows.len()).sum();
    let done = move || answers.with(|answers| answers.len());
    ux! {
        ScrollView {
            padding: 16,
            gap: 12,
            Text {
                color: Color::SecondaryText,
                "Everything that Uxide can do, to try on this device. Say on each card whether it works; then share the report."
            }
            ProgressBar { value: move || done() as f64 / all as f64, label: "Tried" }
            Text { font_size: 14, color: Color::SecondaryText, text: move || format!("{} of {all} tried", done()) }
            for id in 0..SECTIONS.len() as u32 { SectionRow { id: id } }
            Button { on_click: || sheet(Report), "See the report" }
        }
    }
}

#[component]
fn SectionRow(id: u32) -> impl IntoView {
    let answers = use_context::<Answers>();
    let section = &SECTIONS[id as usize];
    let done = move || answers.with(|answers| section.rows.iter().filter(|row| answers.contains_key(**row)).count());
    ux! {
        Row {
            padding: 16,
            gap: 14,
            align: Align::Center,
            background: Color::Surface,
            corner_radius: 14,
            on_click: move || go(Page::Section { id }),
            Icon { path: section.icon, size: 24, color: Color::Accent }
            View {
                grow: 1,
                gap: 2,
                Text { bold: true, text: section.title }
                Text { font_size: 14, color: Color::SecondaryText, text: section.about }
            }
            Text { color: Color::SecondaryText, text: move || format!("{}/{}", done(), section.rows.len()) }
            Icon { path: icons::CHEVRON_RIGHT, size: 18, color: Color::SecondaryText }
        }
    }
}

#[component]
fn Cards(id: u32) -> impl IntoView {
    ux! {
        ScrollView {
            padding: 16,
            gap: 16,
            match id {
                0 => { Looks {} }
                1 => { Input {} }
                2 => { Screens {} }
                3 => { Films {} }
                4 => { Phone {} }
                5 => { Kept {} }
                6 => { Notices {} }
                _ => { Server {} }
            }
        }
    }
}

#[component]
fn Report() -> impl IntoView {
    let (answers, about) = (use_context::<Answers>(), use_context::<About>());
    let text = memo(move || report(&about.device.get(), &answers.get()));
    ux! {
        ScrollView {
            padding: 20,
            gap: 14,
            Text { font_size: 22, bold: true, "Report" }
            Text {
                color: Color::SecondaryText,
                "It names this device, and what you have said and written. What you did not try is not in it, and neither are places, names or numbers from your phone."
            }
            Row {
                gap: 10,
                wrap: true,
                Button { on_click: move || share(&text.get()), "Share" }
                Button { on_click: move || copy_to_clipboard(&text.get()), "Copy" }
                Button {
                    on_click: move || {
                        confirm("Forget all answers and comments?", "The report starts again.", move || {
                            answers.update(|all| all.clear())
                        })
                    },
                    "Start again"
                }
                Button { on_click: dismiss, "Close" }
            }
            Text { selectable: true, font_size: 13, text: text }
        }
    }
}

#[uxide::main(ios, android, web, gtk, windows, mac)]
fn main() {
    notices::wake();
    // From `uxide run` the server of this computer, and the public one otherwise.
    http::set_base_url(&env("API_URL").unwrap_or(app_value!("server").into()));
    uxide::launch(App);
}

#[cfg(all(test, not(any(target_os = "ios", target_os = "android", target_family = "wasm"))))]
mod every_card {
    use uxide::headless::Headless;

    use super::{App, SECTIONS, api};

    /// What the command does, and not an app.
    const NOT_HERE: [&str; 3] = ["Patches", "`uxide test`", "The inspector"];

    /// The names of the table, by the lines that have them.
    fn rows_of_the_table() -> Vec<String> {
        let table = include_str!("../../../docs/support.toml");
        let apps = table.split("name = \"The command\"").next().expect("always a first one");
        // The first names are those of the groups.
        let mut is_group = false;
        let mut rows = Vec::new();
        for line in apps.lines() {
            if line.starts_with("[[") {
                is_group = line == "[[group]]";
            } else if let Some(name) = line.strip_prefix("name = \"").filter(|_| !is_group) {
                rows.push(name.trim_end_matches('"').replace("\\\"", "\""));
            } else if let Some(names) = line.strip_prefix("elements = [") {
                let names = names.trim_end_matches(']').split(", ").map(|name| name.replace('"', "`"));
                rows.push(names.collect::<Vec<_>>().join(", "));
            }
        }
        rows
    }

    #[test]
    fn every_row_of_the_table_has_a_card() {
        let cards: Vec<&str> = SECTIONS.iter().flat_map(|section| section.rows).copied().collect();
        let table = rows_of_the_table();
        assert!(table.len() > 80, "the table was not read: {table:?}");
        for row in &table {
            assert!(cards.contains(&row.as_str()) != NOT_HERE.contains(&row.as_str()), "{row}");
        }
        for card in cards {
            assert!(table.iter().any(|row| row == card), "{card} is not in docs/support.toml");
        }
    }

    #[test]
    fn every_section_shows_its_cards_and_nothing_fails() {
        for (id, section) in SECTIONS.iter().enumerate() {
            let app = Headless::mount(App);
            assert!(app.open_link(&format!("kitchensink://section/{id}")));
            app.answer_from(&api::router(Default::default()));
            let texts = app.texts();
            for row in section.rows {
                assert!(texts.contains(&row.replace('`', "")), "{row} is not in {}", section.title);
            }
            assert_eq!(app.errors(), [""; 0], "{}", section.title);
            assert_eq!(app.unnamed_controls(), [""; 0], "{}", section.title);
        }
    }

    #[test]
    fn a_taken_table_is_said_at_its_field() {
        let (app, server) = (Headless::mount(App), api::router(Default::default()));
        app.open_link("kitchensink://section/7");
        app.answer_from(&server);
        assert!(app.type_text("Name of the table", "one"));
        assert!(app.type_text("E-mail", "ada@example.com"));
        assert!(app.type_text("People", "2"));
        app.click("Book");
        app.answer_from(&server);
        assert!(app.texts().contains(&"Table One is taken".to_string()), "{:?}", app.texts());
        app.type_text("Name of the table", "Two");
        app.click("Book");
        app.answer_from(&server);
        assert_eq!(app.dialogs(), ["Booked: Two for 2"]);
    }

    #[test]
    fn a_tap_on_one_device_is_seen_on_another() {
        let (one, server) = (Headless::mount(App), api::router(Default::default()));
        one.open_link("kitchensink://section/7");
        one.answer_from(&server);
        one.click("Apples");
        one.answer_from(&server);
        one.answer_from(&server);
        assert!(one.buttons().contains(&"🍎 1".to_string()), "{:?}", one.buttons());
    }
}

#[uxide::tests]
mod tests {
    use uxide::testing::Driver;

    async fn the_report_has_what_somebody_said(app: Driver) {
        app.screenshot("home").await;
        app.tap("Looks").await;
        app.see("Each word looks as it says.").await;
        app.tap("Text: works").await;
        app.tap("Icon: does not work").await;
        app.tap("Icon: comment").await;
        app.type_into("Comment on Icon", "Not sharp").await;
        app.screenshot("comment").await;
        app.back().await;
        app.see("2/15").await;
        app.tap("See the report").await;
        app.see("- `Text`: works").await;
        app.see("- `Icon`: DOES NOT WORK\n  Not sharp").await;
        app.see_no("`Canvas`").await;
        app.screenshot("report").await;
    }

    async fn all_sections_open(app: Driver) {
        for (section, card) in [
            ("Looks", "Canvas"),
            ("Input", "IconButton"),
            ("Screens", "List"),
            ("Media", "Lottie"),
            ("Device", "haptic"),
            ("Data", "pick_file"),
            ("Notices", "calls"),
            ("Server", "WebView"),
        ] {
            app.tap(section).await;
            app.see(card).await;
            uxide::sleep(900).await;
            app.see_no("Something went wrong").await;
            app.screenshot(section).await;
            app.back().await;
        }
    }
}
