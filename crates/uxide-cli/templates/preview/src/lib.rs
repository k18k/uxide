//! Uxide Preview: shows an app that is being written on a computer in the same network, and
//! loads it again after every change. The app comes as a package, which runs in an
//! interpreter; its views are the real ones of this phone.

use std::rc::Rc;

use serde::{Deserialize, Serialize};
use uxide::patches::{Base, Gift, Preview, UXIDE, WHOLE};
use uxide::prelude::*;
use uxide::scanning::Scanner;
use uxide::{http, native_module, set_theme, set_theme_mode};

/// Takes every native module along: the build looks for their names in the compiled code.
const MODULES: &str = include_str!("modules.txt");

/// How many projects the first screen remembers.
const KEPT: usize = 10;

/// What the computer says about the app.
#[derive(Debug, Clone, Deserialize)]
struct About {
    /// Counts the versions of the code.
    version: usize,
    /// The version of the command.
    uxide: String,
    app: Preview,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Project {
    name: String,
    place: String,
}

/// A small button over everything, because the app that is shown has the whole screen.
#[native_module(ios, android)]
trait Handle {
    fn show() -> Events<()>;
}

/// Takes the address out of what somebody has scanned or typed.
fn place(text: &str) -> Option<String> {
    let text = text.trim();
    let text = if text.contains("://") { text.to_string() } else { format!("http://{text}") };
    let rest = text.strip_prefix("http://").or_else(|| text.strip_prefix("https://"))?;
    // A computer, and the part that nobody else knows.
    let (computer, secret) = rest.trim_end_matches('/').split_once('/')?;
    (!computer.is_empty() && !secret.is_empty()).then(|| format!("{}/", text.trim_end_matches('/')))
}

async fn load(place: &str) -> Result<(About, Vec<u8>), String> {
    let about = Request::get(format!("{place}app.json"));
    let about = about.await.map_err(|error| {
        format!("Could not reach your computer: {error}. Is this phone in the same network, and does `uxide run --preview` still run?")
    })?;
    match about.status {
        200 => {}
        503 => return Err("The app has not been built yet. Look at the terminal on your computer.".into()),
        _ => return Err("This address has no app. Scan the code that `uxide run --preview` shows now.".into()),
    }
    let about: About = about.json()?;
    let package = Request::get(format!("{place}app.wasm?{}", about.version)).await?;
    Ok((about, package.body))
}

/// Two versions of Uxide may describe an app in different ways.
fn explain(about: &About, error: &str) -> String {
    if error.contains("version") {
        format!(
            "This app was built with Uxide {}, and Uxide Preview has {UXIDE}. Run `uxide preview install` on your \
             computer again.",
            about.uxide
        )
    } else {
        error.to_string()
    }
}

/// What the app has set for itself does not stay for the next one.
fn clean() {
    set_theme(Theme::new());
    set_theme_mode(Mode::System);
    http::set_base_url("");
}

/// Loads the app again each time the computer has new code, until somebody leaves it.
async fn follow(running: Signal<Option<Base>>, base: Base, place: String, mut version: usize) {
    let is_shown = |base: &Base| running.with_untracked(|now| now.as_ref() == Some(base));
    while is_shown(&base) {
        // It answers when there is something new, or after a while.
        let answer = Request::get(format!("{place}changed?after={version}")).await;
        let now = answer.ok().filter(|answer| answer.status == 200);
        let now = now.and_then(|answer| String::from_utf8(answer.body).ok()?.trim().parse::<usize>().ok());
        if !is_shown(&base) {
            return;
        }
        match now {
            Some(now) if now == version => {}
            Some(_) => {
                if let Ok((about, package)) = load(&place).await
                    && is_shown(&base)
                {
                    version = about.version;
                    if let Err(error) = base.swap(&package) {
                        alert("The new code does not fit", &explain(&about, &error));
                    }
                }
            }
            // The computer sleeps, or the command has ended. It may come back.
            None => sleep(2_000).await,
        }
    }
}

#[component]
fn Home(projects: Signal<Vec<Project>>, busy: Signal<bool>, open: Rc<dyn Fn(String)>) -> impl IntoView {
    let typed = signal(String::new());
    let failed = signal(String::new());
    let start = {
        let open = open.clone();
        move |text: &str| match place(text) {
            Some(place) => {
                failed.set(String::new());
                open(place);
            }
            None => failed.set("This is not the code of an app. Scan the one that `uxide run --preview` shows.".into()),
        }
    };
    let (scanned, entered) = (start.clone(), start);
    let scan = move || {
        let scanned = scanned.clone();
        Scanner::scan_only("Point at the code in your terminal", &["qr"]).then(move |code| match code {
            Ok(Some(code)) => scanned(&code.text),
            Ok(None) => {}
            Err(error) => failed.set(error),
        });
    };
    ux! {
        Stack { title: "Uxide Preview",
            ScrollView { padding: 20, gap: 16, grow: 1,
                Text { color: Color::SecondaryText, "Run `uxide run --preview` in the folder of your app, on a computer in the same network." }
                Button { disabled: busy, on_click: scan, "Scan the code" }
                if !failed.with(String::is_empty) { Text { color: Color::Danger, text: failed } }
                TextInput {
                    value: typed,
                    placeholder: "Or type the address",
                    keyboard: Keyboard::Url,
                    return_key: ReturnKey::Go,
                    on_submit: move || entered(&typed.get_untracked()),
                }
                if busy.get() { Spinner {} }
                if !projects.with(Vec::is_empty) { Text { bold: true, "Before" } }
                for Project { name, place } in projects.get() {
                    View {
                        padding: 14, gap: 2, corner_radius: 12, background: Color::Surface,
                        on_click: { let (open, place) = (open.clone(), place.clone()); move || open(place.clone()) },
                        Text { bold: true, "{name}" }
                        Text { font_size: 13, color: Color::SecondaryText, max_lines: 1, "{place}" }
                    }
                }
            }
        }
    }
}

#[component]
pub fn App() -> impl IntoView {
    std::hint::black_box(MODULES);
    let projects = signal(storage::get_json::<Vec<Project>>("projects").unwrap_or_default());
    let running = signal(None::<Base>);
    let busy = signal(false);
    let open = move |place: String| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        spawn(async move {
            let loaded = load(&place).await;
            let started = loaded.and_then(|(about, package)| {
                let base = Base::preview(&package, about.app.clone()).map_err(|error| explain(&about, &error))?;
                Ok((about, base))
            });
            busy.set(false);
            match started {
                Ok((about, base)) => {
                    projects.update(|all| {
                        all.retain(|project| project.place != place && project.name != about.app.name);
                        all.insert(0, Project { name: about.app.name.clone(), place: place.clone() });
                        all.truncate(KEPT);
                    });
                    storage::set_json("projects", &projects.get_untracked());
                    let version = about.version;
                    running.set(Some(base.clone()));
                    spawn(follow(running, base, place, version));
                }
                Err(error) => alert("The app does not open", &error),
            }
        });
    };
    let open: Rc<dyn Fn(String)> = Rc::new(open);
    // A simulator has no camera: `uxide preview install ios --env UXIDE_OPEN=<address>`.
    if let Some(place) = env("UXIDE_OPEN").and_then(|text| place(&text)) {
        open(place);
    }
    ux! {
        match running.get() {
            Some(base) => Shown { base: base, leave: leave(running) },
            None => Home { projects: projects, busy: busy, open: open.clone() },
        }
    }
}

fn leave(running: Signal<Option<Base>>) -> Rc<dyn Fn()> {
    Rc::new(move || {
        if let Some(now) = running.get_untracked() {
            now.close();
        }
        running.set(None);
        clean();
    })
}

/// The app itself, with the button that leads back.
#[component]
fn Shown(base: Base, leave: Rc<dyn Fn()>) -> impl IntoView {
    Handle::show().or_nothing().each(move |()| {
        let leave = leave.clone();
        Dialog::new("Leave this app?")
            .message("Uxide Preview shows its first screen again.")
            .action("Leave")
            .ask(move || leave());
    });
    base.mount(WHOLE, Gift::default())
}

#[uxide::main]
fn main() {
    uxide::launch(App);
}
