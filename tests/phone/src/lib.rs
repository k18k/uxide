//! What only a person with a phone or a Mac can try, one thing after another, and a report of it.

use std::collections::BTreeMap;

use uxide::contacts::Contacts;
use uxide::location::{Accuracy, Location};
use uxide::prelude::*;
use uxide::recording::Recording;
use uxide::scanning::Scanner;

type Answers = Signal<BTreeMap<String, bool>>;
type Results = Signal<BTreeMap<String, String>>;

const ANSWERS: &str = "answers";
const RESULTS: &str = "results";

/// What a device has to show, and how somebody sees that it works.
const CHECKS: [(&str, &str); 15] = [
    ("Scan a QR code", "Any code. Also turned, and in poor light."),
    ("Scan a barcode", "The back of a book or a package. A QR code has to be passed over."),
    ("Take a photo", "It appears below, upright."),
    ("Record and play", "Record, say something, stop. You hear yourself."),
    ("Small window", "Play the film and press its button for a small window. Go to another app: it stays."),
    (
        "Sound with the screen off",
        "Press Play, lock the phone. It goes on, with its title and buttons on the lock screen.",
    ),
    ("Face or finger", "The system asks for it, and the secret appears only afterwards."),
    ("Encrypted database", "Restart the phone and open the app again: the number has grown by one."),
    ("Where am I?", "About right, after a question of the system."),
    ("Somebody from the contacts", "The list of the system opens, and the number appears."),
    ("Notification", "Press, close the app, wait ten seconds. A tap on it opens this app."),
    ("A folder", "Choose one, also in iCloud or Google Drive. The file is written and read again."),
    ("Read aloud", "With VoiceOver or TalkBack: it names the group \"Messages\" and reads both messages in it."),
    ("Scrolling", "Fast through ten thousand rows. It never stutters."),
    ("Haptic feedback", "You feel a short tap. A Mac does not have it."),
];

#[component]
fn App() -> impl IntoView {
    let answers: Answers = signal(storage::get_json(ANSWERS).unwrap_or_default());
    let results: Results = signal(storage::get_json(RESULTS).unwrap_or_default());
    effect(move || storage::set_json(ANSWERS, &answers.get()));
    effect(move || storage::set_json(RESULTS, &results.get()));
    provide_context(answers);
    provide_context(results);
    ux! { Stack { title: "Uxide check", Checks {} } }
}

/// Everything in the order of the app, to be pasted anywhere.
fn report(answers: &BTreeMap<String, bool>, results: &BTreeMap<String, String>) -> String {
    let lines = CHECKS.iter().map(|(name, _)| {
        let answer = match answers.get(*name) {
            Some(true) => "works",
            Some(false) => "DOES NOT WORK",
            None => "not tried",
        };
        let result = results.get(*name).map(|result| format!(" ({result})")).unwrap_or_default();
        format!("- {name}: {answer}{result}\n")
    });
    format!("Uxide check {} on {}\n{}", app_info().version, std::env::consts::OS, lines.collect::<String>())
}

#[component]
fn Checks() -> impl IntoView {
    let answers = use_context::<Answers>();
    let results = use_context::<Results>();
    ux! {
        ScrollView {
            padding: 16,
            gap: 16,
            Text { color: Color::SecondaryText, "Try each one, and say how it went. The report is at the end." }
            Card { check: 0, Scan { check: 0, kinds: &[][..] } }
            Card { check: 1, Scan { check: 1, kinds: &["ean13", "ean8", "code128"][..] } }
            Card { check: 2, Photo {} }
            Card { check: 3, Memo {} }
            Card { check: 4, Film {} }
            Card { check: 5, Song {} }
            Card { check: 6, Secret {} }
            Card { check: 7, Records {} else { Text { "Not there on a computer." } } }
            Card { check: 8, Place {} }
            Card { check: 9, Friend {} }
            Card { check: 10, Reminder {} }
            Card { check: 11, Folder {} }
            Card { check: 12,
                ScrollView { label: "Messages", height: 70, Text { "First message" } Text { "Second message" } }
            }
            Card { check: 13, Button { on_click: || push("Scrolling", Rows), "Open the list" } }
            Card { check: 14, Button { on_click: haptic, "Tap me" } }
            Button { on_click: move || share(&report(&answers.get_untracked(), &results.get_untracked())), "Share the report" }
            Text { selectable: true, font_size: 13, text: move || report(&answers.get(), &results.get()) }
        }
    }
}

#[component]
fn Card(check: i32, children: Children) -> impl IntoView {
    let answers = use_context::<Answers>();
    let results = use_context::<Results>();
    let (name, how) = CHECKS[check as usize];
    let answer = move |works: bool| {
        answers.update(|all| {
            all.insert(name.to_string(), works);
        })
    };
    ux! {
        View {
            padding: 16,
            gap: 8,
            background: Color::Surface,
            corner_radius: 12,
            Text { bold: true, text: format!("{}. {name}", check + 1) }
            Text { color: Color::SecondaryText, font_size: 14, text: how }
            { children }
            if let Some(result) = results.get().get(name).cloned() { Text { "{result}" } }
            Row {
                gap: 8,
                Button { on_click: move || answer(true), label: format!("{name} works"), "Works" }
                Button { on_click: move || answer(false), label: format!("{name} does not work"), "Does not work" }
                Text {
                    text: move || match answers.get().get(name) {
                        Some(true) => "✓",
                        Some(false) => "✗",
                        None => "",
                    }
                }
            }
        }
    }
}

#[component]
fn Scan(check: i32, kinds: &'static [&'static str]) -> impl IntoView {
    let results = use_context::<Results>();
    let scan = move || {
        spawn(async move {
            let hint = "Point at the code";
            let found =
                if kinds.is_empty() { Scanner::scan(hint).await } else { Scanner::scan_only(hint, kinds).await };
            let result = match found {
                Ok(Some(code)) => format!("{}: {}", code.kind, code.text),
                Ok(None) => "closed".to_string(),
                Err(reason) => reason,
            };
            results.update(|all| drop(all.insert(CHECKS[check as usize].0.to_string(), result)));
        })
    };
    ux! { Button { on_click: scan, "Scan" } }
}

#[component]
fn Photo() -> impl IntoView {
    let photo = signal(None::<PickedFile>);
    ux! {
        View {
            gap: 8,
            Button { on_click: move || take_photo(move |file| photo.set(Some(file))), "Take a photo" }
            if let Some(file) = photo.get() { Image { source: file.url, height: 160, alt: "The photo" } }
        }
    }
}

#[component]
fn Memo() -> impl IntoView {
    let running = signal(None::<Recording>);
    let sound = player("");
    let results = use_context::<Results>();
    let tell = move |what: String| results.update(|all| drop(all.insert(CHECKS[3].0.to_string(), what)));
    let press = move || {
        spawn(async move {
            match running.get_untracked() {
                None => match record_audio().await {
                    Ok(recording) => running.set(Some(recording)),
                    Err(reason) => tell(reason),
                },
                Some(recording) => {
                    running.set(None);
                    match recording.stop().await {
                        Ok(memo) => {
                            tell(format!("{} bytes, {}", memo.size, memo.mime));
                            sound.load(memo.url);
                            sound.play();
                        }
                        Err(reason) => tell(reason),
                    }
                }
            }
        })
    };
    ux! { Button { on_click: press, text: move || if running.get().is_some() { "Stop and play" } else { "Record" } } }
}

#[component]
fn Film() -> impl IntoView {
    ux! { Video { source: asset("film.mp4"), controls: true, height: 200 } }
}

#[component]
fn Song() -> impl IntoView {
    let song = player(asset("film.mp4"));
    song.set_repeat(true);
    song.keep_playing("Four tones", "Uxide");
    ux! { Button { on_click: move || song.toggle(), text: move || if song.is_playing() { "Pause" } else { "Play" } } }
}

#[component]
fn Secret() -> impl IntoView {
    let results = use_context::<Results>();
    let tell = move |what: &str| results.update(|all| drop(all.insert(CHECKS[6].0.to_string(), what.to_string())));
    let open = move || {
        spawn(async move {
            if let Err(reason) = GuardedSecrets::set("check", "the secret").await {
                return tell(&reason);
            }
            match GuardedSecrets::get("check", "Show the secret", "Cancel").await {
                Some(found) => tell(&format!("it says: {found}")),
                None => tell("nothing was given out"),
            }
        })
    };
    ux! { Button { on_click: open, "Show the secret" } }
}

/// Counts the starts of the app, in a file that nobody else can read.
#[component(ios, android)]
fn Records() -> impl IntoView {
    let count = signal(String::from("…"));
    spawn(async move {
        let steps = vec![
            Sql::new("CREATE TABLE IF NOT EXISTS starts (id INTEGER PRIMARY KEY)"),
            Sql::new("INSERT INTO starts DEFAULT VALUES"),
            Sql::new("SELECT count(*) FROM starts"),
        ];
        let read = Database::encrypted("check.db").run(steps).await.and_then(|rows| rows[2].read::<(i64,)>());
        count.set(match read {
            Ok(rows) => rows.first().map_or("nothing".to_string(), |(starts,)| starts.to_string()),
            Err(reason) => reason,
        });
    });
    ux! { Text { "Opened: {count}" } }
}

#[component]
fn Place() -> impl IntoView {
    let results = use_context::<Results>();
    let ask = move || {
        spawn(async move {
            // The report must not say where somebody lives.
            let result = match Location::current(Accuracy::Block).await {
                Ok(place) => {
                    alert("You are here", &format!("{:.3}, {:.3}", place.latitude, place.longitude));
                    "found".to_string()
                }
                Err(reason) => reason,
            };
            results.update(|all| drop(all.insert(CHECKS[8].0.to_string(), result)));
        })
    };
    ux! { Button { on_click: ask, "Where am I?" } }
}

#[component]
fn Friend() -> impl IntoView {
    let results = use_context::<Results>();
    let pick = move || {
        spawn(async move {
            // As above: no names and numbers in the report.
            let result = match Contacts::pick_phone().await {
                Some(picked) => {
                    alert(&picked.name, &picked.value);
                    "chosen"
                }
                None => "closed",
            };
            results.update(|all| drop(all.insert(CHECKS[9].0.to_string(), result.to_string())));
        })
    };
    ux! { Button { on_click: pick, "Choose somebody" } }
}

#[component]
fn Reminder() -> impl IntoView {
    let results = use_context::<Results>();
    let plan = move || {
        spawn(async move {
            let is_allowed = Notifications::ask().await;
            if is_allowed {
                Notifications::show("check", "Uxide check", "Tap me", 10, Some("/".to_string())).await;
            }
            let result = if is_allowed { "planned" } else { "not allowed" };
            results.update(|all| drop(all.insert(CHECKS[10].0.to_string(), result.to_string())));
        })
    };
    ux! { Button { on_click: plan, "In ten seconds" } }
}

#[component]
fn Folder() -> impl IntoView {
    let results = use_context::<Results>();
    let choose = move || {
        spawn(async move {
            let tried = async || {
                let Some(folder) = Folders::pick().await else { return Ok("closed".to_string()) };
                Folders::write(folder.clone(), "uxide-check.txt", b"It works".to_vec().into()).await?;
                let read = Folders::read(folder.clone(), "uxide-check.txt").await?;
                Folders::remove(folder, "uxide-check.txt").await?;
                Ok::<_, String>(format!("read {} bytes", read.0.len()))
            };
            let result = tried().await.unwrap_or_else(|reason| reason);
            results.update(|all| drop(all.insert(CHECKS[11].0.to_string(), result)));
        })
    };
    ux! { Button { on_click: choose, "Choose a folder" } }
}

#[component]
fn Rows() -> impl IntoView {
    ux! {
        List {
            count: 10_000,
            grow: 1,
            row: |index| ux! {
                Row {
                    padding: 12,
                    gap: 12,
                    align: Align::Center,
                    View { width: 40, height: 40, corner_radius: 20, background: Color::Accent }
                    View { Text { bold: true, "Row {index}" } Text { color: Color::SecondaryText, "Something about it" } }
                }
            },
        }
    }
}

#[uxide::main]
fn main() {
    uxide::launch(App);
}

#[uxide::tests]
mod tests {
    use uxide::testing::Driver;

    async fn the_report_has_what_somebody_said(app: Driver) {
        app.see("Take a photo: not tried").await;
        app.tap("Take a photo works").await;
        app.see("Take a photo: works").await;
        app.tap("Haptic feedback does not work").await;
        app.see("Haptic feedback: DOES NOT WORK").await;
        app.screenshot("checks").await;
    }

    async fn the_long_list_opens(app: Driver) {
        app.tap("Open the list").await;
        app.see("Row 3").await;
    }
}
