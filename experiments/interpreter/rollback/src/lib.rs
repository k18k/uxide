//! An app with three kinds of mistakes, to see what is left of it after a panic.
use std::cell::RefCell;
use uxide::headless::Headless;
use uxide::prelude::*;

thread_local!(static APP: RefCell<Option<Headless>> = const { RefCell::new(None) });

#[component]
fn App() -> impl IntoView {
    let count = signal(1);
    let watched = signal(0);
    effect(move || assert!(watched.get() == 0, "in an effect"));
    let notes = signal((0..20_000).map(|n| format!("note number {n}")).collect::<Vec<_>>());
    ux! {
        View {
            Button { on_click: move || count.update(|n| *n += 1), "Add" }
            Button { on_click: move || { count.set(50); panic!("in a handler") }, "Handler" }
            Button { on_click: move || count.update(|_| panic!("in update")), "Update" }
            Button { on_click: move || { count.set(60); watched.set(1) }, "Effect" }
            Text { "{count}" }
            Text { text: move || notes.with(|notes| notes.len().to_string()) }
        }
    }
}

fn with<R>(run: impl FnOnce(&Headless) -> R) -> R {
    APP.with_borrow(|app| run(app.as_ref().unwrap()))
}

#[unsafe(no_mangle)] pub extern "C" fn start() { let app = Headless::mount(App); APP.set(Some(app)); }
#[unsafe(no_mangle)] pub extern "C" fn tap(which: u32) { with(|app| app.click(["Add", "Handler", "Update", "Effect"][which as usize])); }
/// The number on the screen.
#[unsafe(no_mangle)] pub extern "C" fn shown() -> u32 { with(|app| app.texts().iter().find_map(|text| text.parse().ok()).unwrap_or(0)) }
