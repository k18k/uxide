//! What stays on the device, and what goes out as a file.

use uxide::crashes::CrashReport;
use uxide::jobs::Job;
use uxide::prelude::*;
use uxv::Uxv;

use crate::checks::{Absent, Card, Said};

pub const ROWS: &[&str] = &[
    "`storage`",
    "`Secrets`",
    "`GuardedSecrets`",
    "`Database`",
    "`Database::encrypted`",
    "`data_dir`, `cache_dir`",
    "`Folders`: a folder of the user",
    "`pick_file`",
    "`share`, `share_file`, `save_file`",
    "`background_job`",
    "`on_crash_report`",
];

/// The last crash, which the app hears of at its next start.
#[derive(Clone, Copy)]
struct LastCrash(Signal<String>);

pub fn watch() {
    let last = signal(String::new());
    provide_context(LastCrash(last));
    on_crash_report(move |report: CrashReport| last.set(format!("Last time: {}", report.message)));
}

/// How often the card was seen, kept by what it is about.
fn next(count: Option<u32>) -> u32 {
    count.unwrap_or(0) + 1
}

#[component]
pub fn Kept() -> impl IntoView {
    let starts = next(storage::get_json("seen"));
    storage::set_json("seen", &starts);
    let crash = use_context::<LastCrash>();
    ux! {
        Card {
            row: ROWS[0],
            how: "Leave this page and come back, then close the app and start it again: the number grows by one each time.",
            Text { text: format!("Seen {starts} times") }
        }
        Card { row: ROWS[1], how: "The same, kept in the safe place of the system.", Hidden {} }
        Card {
            row: ROWS[2],
            how: "The system asks for your face or your finger. Only then the secret appears.",
            Guarded {} else { Absent {} }
        }
        Card {
            row: ROWS[3],
            how: "Each line has its number from SQLite. They are still there after a restart.",
            Notes {} else { Absent {} }
        }
        Card {
            row: ROWS[4],
            how: "Counts in a file that nobody else can read. Restart the phone too: the number is still right.",
            Sealed {} else { Absent {} }
        }
        Card { row: ROWS[5], how: "The folders of this app, and a file that is written and read again.", OwnFile {} }
        Card {
            row: ROWS[6],
            how: "Choose a folder, also in iCloud or Google Drive. A file is written, read and deleted again. The app still knows the folder after a restart.",
            UserFolderCard {} else { Absent {} }
        }
        Card { row: ROWS[7], how: "Any file, also from a cloud. Its name and size are right.", AnyFile {} }
        Card {
            row: ROWS[8],
            how: "The sheet of the system opens, and another app gets the text or the file.",
            HandOut {}
        }
        Card {
            row: ROWS[9],
            how: "The bar moves and the page still scrolls while primes are counted. Stop ends it at once.",
            Primes {}
        }
        Card {
            row: ROWS[10],
            how: "The button breaks the app on purpose. If it closes, start it again: what happened stands here.",
            Button {
                on_click: || confirm("Break the app?", "Nothing is lost.", || panic!("Broken on purpose")),
                "Break the app"
            }
            Said { text: crash.0 }
        }
    }
}

#[component]
fn Hidden() -> impl IntoView {
    let said = signal(String::new());
    spawn(async move {
        let count = next(Secrets::get("seen").await.and_then(|text| text.parse().ok()));
        Secrets::set("seen", count.to_string()).await;
        said.set(format!("Seen {count} times"));
    });
    ux! { Said { text: said } }
}

#[component(ios, android, mac)]
fn Guarded() -> impl IntoView {
    let said = signal(String::new());
    let open = async move || {
        if let Err(reason) = GuardedSecrets::set("secret", "Forty-two").await {
            return said.set(reason);
        }
        let found = GuardedSecrets::get("secret", "Show the secret", "Cancel").await;
        said.set(found.map_or("Nothing was given out".into(), |secret| format!("The secret: {secret}")));
    };
    ux! { Button { on_click: async move || open().await, "Show the secret" } Said { text: said } }
}

#[component(not(web))]
fn Notes() -> impl IntoView {
    let (notes, said) = (signal(Vec::<(i64, String)>::new()), signal(String::new()));
    let run = move |step: Option<Sql>| {
        spawn(async move {
            let table = "CREATE TABLE IF NOT EXISTS notes (id INTEGER PRIMARY KEY, text TEXT NOT NULL)";
            let mut steps = vec![Sql::new(table)];
            steps.extend(step);
            steps.push(Sql::new("SELECT id, text FROM notes ORDER BY id DESC LIMIT 5"));
            let found = Database::run("kitchen.db", steps).await;
            match found.and_then(|rows| rows.last().expect("one for each step").read()) {
                Ok(all) => notes.set(all),
                Err(reason) => said.set(reason),
            }
        })
    };
    run(None);
    ux! {
        Row {
            gap: 12,
            Button {
                on_click:
                    move || run(Some(Sql::new("INSERT INTO notes (text) VALUES (?)").bind(format::time(Time::now())))),
                "Write the time"
            }
            Button { on_click: move || run(Some(Sql::new("DELETE FROM notes"))), "Delete all" }
        }
        for (id, text) in notes.get() { Text { "{id}. {text}" } }
        Said { text: said }
    }
}

#[component(ios, android)]
fn Sealed() -> impl IntoView {
    let said = signal(String::new());
    spawn(async move {
        let steps = vec![
            Sql::new("CREATE TABLE IF NOT EXISTS seen (id INTEGER PRIMARY KEY)"),
            Sql::new("INSERT INTO seen DEFAULT VALUES"),
            Sql::new("SELECT count(*) FROM seen"),
        ];
        let found = Database::encrypted("sealed.db").run(steps).await.and_then(|rows| rows[2].read::<(i64,)>());
        said.set(match found {
            Ok(rows) => format!("Seen {} times", rows.first().map_or(0, |(count,)| *count)),
            Err(reason) => reason,
        });
    });
    ux! { Said { text: said } }
}

#[component]
fn OwnFile() -> impl IntoView {
    let said = signal(String::new());
    let write = move || {
        let Some(folder) = data_dir() else { return said.set("A browser has no folders".into()) };
        let file = folder.join("kitchen.txt");
        let result = std::fs::write(&file, "It works").and_then(|()| std::fs::read_to_string(&file));
        said.set(match result {
            Ok(text) => format!("{text}: {}", file.display()),
            Err(reason) => reason.to_string(),
        });
    };
    ux! { Button { on_click: write, "Write a file" } Said { text: said } }
}

#[component(not(web))]
fn UserFolderCard() -> impl IntoView {
    use uxide::folders::UserFolder;
    let (said, folder) = (signal(String::new()), signal(storage::get("folder")));
    let try_it = async |folder: UserFolder| {
        const NAME: &str = "kitchen-sink.txt";
        Folders::write(folder.clone(), NAME, b"It works".to_vec().into()).await?;
        let read = Folders::read(folder.clone(), NAME).await?;
        Folders::remove(folder.clone(), NAME).await?;
        Ok::<_, String>(format!("Wrote and read {} bytes in {}", read.0.len(), folder.name()))
    };
    let choose = async move || {
        let Some(chosen) = Folders::pick().await else { return said.set("closed".into()) };
        storage::set("folder", chosen.url());
        folder.set(Some(chosen.url().to_string()));
        said.set(try_it(chosen).await.unwrap_or_else(|reason| reason));
    };
    ux! {
        Button { on_click: async move || choose().await, "Choose a folder" }
        if let Some(url) = folder.get() {
            Button {
                on_click: move || {
                    let folder = UserFolder::from_url(url.clone());
                    spawn(async move { said.set(try_it(folder).await.unwrap_or_else(|reason| reason)) })
                },
                "The same folder again"
            }
        }
        Said { text: said }
    }
}

#[component]
fn AnyFile() -> impl IntoView {
    let said = signal(String::new());
    let pick = move || pick_file(move |file| said.set(format!("{}, {} bytes, {}", file.name, file.size, file.mime)));
    ux! { Button { on_click: pick, "Choose a file" } Said { text: said } }
}

#[component]
fn HandOut() -> impl IntoView {
    let said = signal(String::new());
    let save = move || {
        save_file("kitchen-sink.txt", "text/plain", "From the kitchen sink", move |saved| {
            said.set(match saved {
                Ok(true) => "Saved".into(),
                Ok(false) => "Closed".into(),
                Err(reason) => reason,
            })
        })
    };
    ux! {
        Row {
            gap: 12,
            wrap: true,
            Button { on_click: || share("From the kitchen sink of Uxide"), "Share a text" }
            Button {
                on_click: || share_file("kitchen-sink.txt", "text/plain", "From the kitchen sink"),
                "Share a file"
            }
            Button { on_click: save, "Save a file" }
        }
        Said { text: said }
    }
}

#[derive(Uxv)]
struct Until(u32);

/// Counts on another thread, or in a worker of the browser.
fn primes(job: &Job<f64>, until: Until) -> u32 {
    let mut count = 0;
    for number in 2..until.0 {
        if number % 5000 == 0 {
            job.report(f64::from(number) / f64::from(until.0));
            if job.is_cancelled() {
                break;
            }
        }
        count += u32::from((2..).take_while(|part| part * part <= number).all(|part| number % part != 0));
    }
    count
}

#[component]
fn Primes() -> impl IntoView {
    let (share, said) = (signal(0.0), signal(String::new()));
    // What stops it is no value to look at, so the button follows a signal of its own.
    let (running, stopper) = (signal(false), stored(std::cell::Cell::new(None::<uxide::jobs::Stopper>)));
    let count = move || {
        let job = background_job(primes, Until(3_000_000)).on_report(move |done| share.set(done));
        stopper.with(|own| own.set(Some(job.stopper())));
        running.set(true);
        said.set(String::new());
        spawn(async move {
            said.set(
                job.await
                    .map_or("Stopped".into(), |count| format!("{} primes below three million", format::number(count))),
            );
            running.set(false);
        });
    };
    ux! {
        ProgressBar { value: share, label: "Done" }
        Row {
            gap: 12,
            Button { disabled: running, on_click: count, "Count" }
            Button {
                on_click: move || stopper.with(|own| own.take().iter().for_each(uxide::jobs::Stopper::stop)),
                "Stop"
            }
        }
        Said { text: said }
    }
}
