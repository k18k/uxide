//! Every step of a `Driver`, on the views that it has to find: `cargo test`, and
//! `uxide test` on a platform.

use std::cell::RefCell;

use uxide::prelude::*;
use uxide::ringing::{Ring, Ringing};

thread_local! {
    /// What has become of the calls. Each test of `cargo test` has a thread of its own.
    static CALLS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

const TEA: &str = "https://example.com/tea";

#[derive(Route)]
enum Page {
    #[route("/")]
    Home,
    #[route("/details")]
    Details,
}

#[component]
fn App() -> impl IntoView {
    routes(
        || Page::Home,
        |page| match page {
            Page::Home => {}
            Page::Details => push("Details", Details),
        },
    );
    ux! {
        Tabs {
            Tab { title: "Shop", icon: icons::HOME, Stack { title: "Shop", Shop {} } }
            Tab { title: "More", icon: icons::SETTINGS, Stack { title: "More", More {} } }
        }
    }
}

#[component]
fn Shop() -> impl IntoView {
    let (name, count) = (signal(String::new()), signal(0));
    let (color, sent) = (signal(Some("r")), signal(String::from("nothing")));
    let typing = signal(false);
    let (locked, wishes) = (signal(false), signal(String::new()));
    let kept = signal(storage::get_json::<u32>("kept").unwrap_or(0));
    effect(move || storage::set_json("kept", &kept.get()));
    ux! {
        ScrollView {
            padding: 16,
            gap: 12,
            TextInput {
                value: name,
                placeholder: "Name",
                on_focus: move || typing.set(true),
                on_blur: move || typing.set(false),
                on_submit: move || sent.set(format!("{} by return", name.get_untracked())),
            }
            Text { "Hello, {name}!" }
            Text { "Sent: {sent}" }
            Text { "Typing: {typing}" }
            Button {
                on_click: move || {
                    count.update(|count| *count += 1);
                    kept.update(|kept| *kept += 1);
                },
                "Count"
            }
            Text { "Counted {count}, kept {kept}" }
            Row {
                padding: 8,
                on_click: move || sent.set("a row".into()),
                on_long_press: move || sent.set("a long press".into()),
                Text { "A row" }
            }
            Links { sent }
            Switch {
                label: "Locked",
                checked: locked,
                on_change: move |wanted| {
                    wishes.update(|wishes| wishes.push_str(if wanted { "+" } else { "-" }));
                    // Only the second time it is saved.
                    locked.set(wishes.with(|wishes| wishes == "++"));
                },
            }
            Text { "Wishes: {wishes}, locked: {locked}" }
            Select { label: "Color", value: color, options: [(Some("r"), "Red"), (Some("g"), "Green")] }
            Text { text: move || format!("Color: {}", color.get().unwrap_or("none")) }
            Button { menu: [MenuItem::new("Rename", move || sent.set("renamed".into()))], "Actions" }
            Button { on_click: move || confirm("Delete?", "For ever.", move || sent.set("deleted".into())), "Delete" }
            Button { on_click: || push("Details", Details), "Details" }
            Button { on_click: || go(Page::Details), "By address" }
            Button { on_click: async move || sent.set(ring().await), "Ring" }
            Button {
                on_click: || Ring::new("3", "Ada").own_sound().link("/details").ring(),
                "Somebody calls"
            }
            Button { on_click: || Ring::new("4", "Ola").call(), "Call Ola" }
            Button { on_click: move || sent.set(CALLS.with_borrow(|calls| calls.join(" "))), "Calls so far" }
            Button { on_click: || sheet(Terms), "Terms" }
            Button { on_click: || sheet(Way), "Another way" }
            View { height: 2000 }
            Button { on_click: move || sent.set("far away".into()), "Far below" }
        }
    }
}

/// Texts of which a part can be tapped, in a row that can be tapped too.
#[component]
fn Links(sent: Signal<String>) -> impl IntoView {
    let ready = signal(false);
    let say = move |what: &'static str| move || sent.set(what.into());
    ux! {
        Row {
            on_click: say("the message"),
            Text {
                spans: [
                    "Ask ".into(),
                    Span::new("@ada").bold().color(Color::Accent).on_click(say("a mention")),
                    " about all that there is to know".into(),
                ]
            }
        }
        Text {
            selectable: true,
            spans: [
                "Words that are so many that the line ends before the ".into(),
                Span::new("link that goes on in the next one").underline().on_click(say("a long link")),
                ", and then some.".into(),
            ]
        }
        Row {
            on_click: say("the short one"),
            Text {
                max_lines: 1,
                spans: [
                    Span::new("First").color(Color::Accent).on_click(say("the first")),
                    " of a line that is much too long for the phone and so has an end that nobody can read".into(),
                ]
            }
        }
        Text {
            spans: move || match ready.get() {
                false => vec!["Nothing to open".into()],
                true => vec!["Now there are ".into(), Span::new("terms").color(Color::Accent).on_click(say("the terms"))],
            }
        }
        Button { on_click: move || ready.set(true), "Load the terms" }
    }
}

/// A call comes in while the app is used, and the caller gives up.
async fn ring() -> String {
    Ring::new("1", "Ada").text("A call").own_sound().link("/details").seconds(5).ring();
    Ringing::stop("1");
    // One that the user starts.
    Ring::new("2", "Ola").video().call();
    Ringing::connected("2");
    Ringing::stop("2");
    "it rang".into()
}

#[component]
fn Way() -> impl IntoView {
    ux! {
        View {
            padding: 24,
            Button {
                on_click: || {
                    dismiss();
                    push("Details", Details);
                },
                "To the details"
            }
        }
    }
}

#[component]
fn Details() -> impl IntoView {
    let note = signal(String::new());
    ux! {
        View {
            padding: 16,
            Text { "All about it" }
            TextInput { value: note, multiline: true, placeholder: "Note", height: 80 }
            Text { "Note: {note}" }
        }
    }
}

#[component]
fn Terms() -> impl IntoView {
    let agreed = signal(false);
    ux! {
        View {
            padding: 16,
            Text { "The terms" }
            Checkbox { value: agreed, "I agree" }
            if agreed.get() { Text { "Thank you" } }
            Button { on_click: dismiss, "Close" }
        }
    }
}

#[component]
fn More() -> impl IntoView {
    let answer = signal(String::from("no answer"));
    let (key, chosen) = (signal(String::from("none")), signal(0));
    shortcut("Ctrl+K", "Look for something", move || key.set("a shortcut".into()));
    on_key(move |pressed| {
        key.set(format!("{pressed:?}"));
        false
    });
    let ask = move || {
        Request::get(TEA).send(move |result| answer.set(result.map_or_else(|error| error, |answer| answer.text())))
    };
    ux! {
        View {
            padding: 16,
            Button { on_click: ask, "Ask" }
            List {
                count: 50,
                height: 150,
                row: move |index| {
                    ux! {
                        View {
                            context_menu: move || {
                                let mark = move || answer.set(format!("marked {index}"));
                                [MenuItem::new("Mark", mark)]
                            },
                            Text { "Row {index}" }
                        }
                    }
                },
                on_select: move |index| chosen.set(index),
            }
            Text { "Chosen: {chosen}" }
            Text { "Answer: {answer}" }
            Text { "Key: {key}" }
        }
    }
}

#[uxide::wake]
fn wake() {
    Ringing::on_event(async |id, event| CALLS.with_borrow_mut(|calls| calls.push(format!("{id}{event:?}"))));
}

#[uxide::main(ios, android, web, mac)]
fn main() {
    wake();
    uxide::launch(App);
}

#[uxide::tests]
mod tests {
    use uxide::testing::Driver;

    async fn taps_a_part_of_a_text_and_what_is_beside_it(app: Driver) {
        app.tap("@ada").await;
        app.see("Sent: a mention").await;
        app.tap("Ask @ada about all that there is to know").await;
        app.see("Sent: the message").await;
        app.tap("link that goes on in the next one").await;
        app.see("Sent: a long link").await;
        app.tap("First").await;
        app.see("Sent: the first").await;
        app.tap("First of a line that is much too long for the phone and so has an end that nobody can read").await;
        app.see("Sent: the short one").await;
        app.screenshot("links").await;
        app.tap("Load the terms").await;
        app.tap("terms").await;
        app.see("Sent: the terms").await;
    }

    async fn it_taps_and_presses_long(app: Driver) {
        app.tap("Count").await;
        app.tap("Count").await;
        app.see("Counted 2, kept 2").await;
        app.tap("A row").await;
        app.see("Sent: a row").await;
        app.long_press("A row").await;
        app.see("Sent: a long press").await;
    }

    async fn each_test_starts_with_nothing_stored(app: Driver) {
        app.see("Counted 0, kept 0").await;
        app.tap("Count").await;
        app.see("kept 1").await;
    }

    async fn it_types_in_a_field_and_presses_return(app: Driver) {
        app.type_into("Name", "Ada").await;
        app.see("Hello, Ada!").await;
        app.type_into("Name", "Zoë").await;
        app.see("Hello, Zoë!").await;
        app.submit("Name").await;
        app.see("Sent: Zoë by return").await;
        app.type_into("Name", "").await;
        app.see("Hello, !").await;
    }

    async fn a_tap_beside_a_field_closes_the_keyboard_and_a_button_does_not(app: Driver) {
        if cfg!(not(any(target_os = "ios", target_os = "android"))) || cfg!(target_abi = "macabi") {
            // A computer has no keyboard on its screen, and browsers do this by themselves.
            return;
        }
        app.type_into("Name", "Ada").await;
        app.see("Typing: true").await;
        app.tap("Count").await;
        app.see("Counted 1").await;
        app.see("Typing: true").await;
        app.tap("Hello, Ada!").await;
        app.see("Typing: false").await;
    }

    async fn it_chooses_in_a_select_and_in_a_menu(app: Driver) {
        app.choose("Color", "Green").await;
        app.see("Color: g").await;
        app.choose("Actions", "Rename").await;
        app.see("Sent: renamed").await;
    }

    async fn a_switch_goes_back_until_its_change_is_saved(app: Driver) {
        app.tap("Locked").await;
        app.see("Wishes: +, locked: false").await;
        // It would ask for "off" now if it had stayed.
        app.tap("Locked").await;
        app.see("Wishes: ++, locked: true").await;
        app.tap("Locked").await;
        app.see("Wishes: ++-, locked: false").await;
    }

    async fn it_answers_a_dialog(app: Driver) {
        app.tap("Delete").await;
        app.see("For ever.").await;
        app.tap("OK").await;
        app.see("Sent: deleted").await;
        app.see_no("For ever.").await;
    }

    async fn it_opens_a_screen_and_goes_back(app: Driver) {
        app.tap("Details").await;
        app.see("All about it").await;
        app.type_into("Note", "Two bottles").await;
        app.see("Note: Two bottles").await;
        app.back().await;
        app.see("Counted 0").await;
        app.see_no("All about it").await;
    }

    async fn a_call_that_rings_leaves_the_screens_alone(app: Driver) {
        if !cfg!(target_os = "ios") || cfg!(target_abi = "macabi") {
            // On Android a banner would lie over the buttons of the next tests, and others have no calls.
            return;
        }
        app.tap("Ring").await;
        app.see("Sent: it rang").await;
        app.tap("By address").await;
        app.see("All about it").await;
    }

    async fn it_answers_a_call_and_hangs_up(app: Driver) {
        if cfg!(any(target_family = "wasm", target_abi = "macabi")) {
            // These have no calls of the system.
            return;
        }
        app.tap("Somebody calls").await;
        app.answer_call().await;
        app.see("All about it").await;
        app.back().await;
        if cfg!(target_os = "android") {
            app.tap("Calls so far").await;
            app.see("Sent: 3Rings 3Answered").await;
            return;
        }
        app.mute_call(true).await;
        app.end_call().await;
        app.tap("Call Ola").await;
        app.mute_call(false).await;
        app.end_call().await;
        app.tap("Calls so far").await;
        app.see("Sent: 3Rings 3Answered 3Muted(true) 3Ended 4Muted(false) 4Ended").await;
    }

    async fn it_declines_a_call(app: Driver) {
        if cfg!(any(target_family = "wasm", target_abi = "macabi")) {
            return;
        }
        app.tap("Somebody calls").await;
        app.end_call().await;
        app.tap("Calls so far").await;
        app.see("Sent: 3Rings 3Declined").await;
    }

    async fn it_works_in_a_sheet(app: Driver) {
        app.tap("Terms").await;
        app.see("The terms").await;
        app.tap("I agree").await;
        app.see("Thank you").await;
        app.tap("Close").await;
        app.see_no("The terms").await;
        app.tap("Count").await;
        app.see("Counted 1").await;
    }

    async fn a_screen_opens_from_a_sheet_that_closes(app: Driver) {
        app.tap("Another way").await;
        app.tap("To the details").await;
        app.see("All about it").await;
        app.back().await;
        app.see("Counted 0").await;
    }

    async fn it_scrolls_to_what_it_taps(app: Driver) {
        app.tap("Far below").await;
        app.see("Sent: far away").await;
    }

    async fn it_answers_a_request_and_keeps_a_picture(app: Driver) {
        app.tap("More").await;
        app.tap("Ask").await;
        app.respond(super::TEA, Ok((200, "green"))).await;
        app.see("Answer: green").await;
        assert!(app.size("Ask").await.is_none_or(|(width, height)| width > 10.0 && height > 10.0));
        app.screenshot("asked").await;
        app.tap("Row 2").await;
        app.see("Chosen: 2").await;
    }

    async fn it_presses_keys(app: Driver) {
        app.tap("More").await;
        app.see("Key: none").await;
        app.press_key("Ctrl+K").await;
        app.see("Key: a shortcut").await;
        app.press_key("a").await;
        app.see_no("a shortcut").await;
    }
}
