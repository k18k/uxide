//! `examples/tour` with its screens compiled in, and with the same ones from a package.

use std::process::Command;

use base::Base;
use uxide::headless::Headless;
use uxide::prelude::*;

const API: &str = "https://jsonplaceholder.typicode.com";
const POSTS: &str = r#"[
    {"id": 1, "title": "First post", "body": "Body one"},
    {"id": 2, "title": "Second post", "body": "Body two"}
]"#;
const COMMENTS: &str = r#"[{"name": "Ada", "body": "Nice"}]"#;

fn package() -> Vec<u8> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    let built = Command::new(env!("CARGO"))
        .args(["build", "--release", "-p", "tour-screens", "--target", "wasm32-wasip1"])
        .current_dir(folder)
        .status()
        .expect("Cargo is there");
    assert!(built.success());
    std::fs::read(format!("{folder}/target/wasm32-wasip1/release/tour_screens.wasm")).expect("Cargo has built it")
}

/// Everything a person, or the phone, can notice.
#[derive(Debug, PartialEq)]
struct Seen {
    texts: Vec<String>,
    writes: Vec<usize>,
    buttons: Vec<String>,
    is_disabled: Vec<Option<bool>>,
    images: Vec<String>,
    icons: Vec<String>,
    labels: Vec<String>,
    lists: Vec<usize>,
    natives: Vec<String>,
    screens: (Vec<String>, Option<String>, Vec<String>, usize),
    dialogs: (Vec<String>, Vec<String>),
    requests: (Vec<String>, usize),
    phone: (Vec<String>, Option<String>, usize, Option<String>),
    focused: Option<String>,
    mode: Mode,
    errors: Vec<String>,
}

fn seen(app: &Headless) -> Seen {
    Seen {
        texts: app.texts(),
        writes: app.text_writes(),
        buttons: app.buttons(),
        is_disabled: app.buttons().iter().map(|label| app.is_disabled(label)).collect(),
        images: app.images(),
        icons: app.icons(),
        labels: app.labels(),
        lists: app.list_counts(),
        natives: app.natives(),
        screens: (app.pushed_titles(), app.title(), app.header_actions(), app.sheets()),
        dialogs: (app.dialogs(), app.dialog_buttons()),
        requests: (app.pending_requests(), app.sent_requests().len()),
        phone: (app.opened_urls(), app.clipboard(), app.haptics(), app.stored("user")),
        focused: app.focused(),
        mode: theme_mode(),
        errors: app.errors(),
    }
}

type Step = (&'static str, fn(&Headless) -> bool);

const STEPS: &[Step] = &[
    ("start", |_| true),
    ("the posts do not come", |app| app.respond(&format!("{API}/posts"), Err("No connection"))),
    ("try again", |app| app.click("Try again")),
    ("the posts come", |app| app.respond(&format!("{API}/posts"), Ok((200, POSTS)))),
    ("scroll", |app| {
        app.scroll_list_to(1);
        app.scroll_list_to(0);
        true
    }),
    ("open a post", |app| app.select_row(1)),
    ("its comments come", |app| app.respond(&format!("{API}/posts/2/comments"), Ok((200, COMMENTS)))),
    ("open it in the browser", |app| app.click("Open in browser")),
    ("go back", |app| app.back()),
    ("open the other one", |app| app.select_row(0)),
    ("go back again", |app| app.back()),
    ("open the first one, which is cached", |app| app.select_row(1)),
    ("and back", |app| app.back()),
    ("the account", |app| app.select_tab("Account")),
    ("half an address", |app| app.type_text("Email", "ada@example")),
    ("a whole one", |app| app.type_text("Email", "ada@example.com")),
    ("a short password", |app| app.type_text("Password", "abc")),
    ("submit too early", |app| app.submit("Password")),
    ("a long one", |app| app.type_text("Password", "secret1")),
    ("submit", |app| app.submit("Password")),
    ("a sheet", |app| app.click("About")),
    ("close it", |app| app.click("Close")),
    ("the sheet again", |app| app.click("About")),
    ("swipe it away", |app| app.swipe_away_sheet()),
    ("sign out", |app| app.click("Sign out")),
    ("not yet", |app| app.answer_dialog(false)),
    ("sign out again", |app| app.click("Sign out")),
    ("yes", |app| app.answer_dialog(true)),
    ("the counter", |app| app.select_tab("Counter")),
    ("five taps", |app| (0..5).all(|_| app.click("Increment"))),
    ("hide the history", |app| app.toggle(0)),
    ("show it", |app| app.toggle(0)),
    ("dark", |app| app.toggle(1)),
    ("copy", |app| app.click("Copy the count")),
    ("reset", |app| app.click("Reset")),
    ("not dark any more", |app| app.toggle(1)),
    ("back to the posts, which are still there", |app| app.select_tab("Posts")),
];

fn run(app: &Headless) -> Vec<Seen> {
    let step = |(name, step): &Step| {
        assert!(step(app), "`{name}` is not possible: {:#?}", seen(app));
        app.advance(0);
        seen(app)
    };
    STEPS.iter().map(step).collect()
}

#[test]
fn the_screens_of_the_tour_do_the_same_from_a_package() {
    let compiled = run(&Headless::mount(|| tour_screens::shell(tour_screens::compiled)));
    let base = Base::load(&package()).unwrap();
    let screens = base.clone();
    let app = Headless::mount(move || tour_screens::shell(move |name| screens.mount(name, Default::default())));
    let packaged = run(&app);
    for (((name, _), compiled), packaged) in STEPS.iter().zip(compiled).zip(packaged) {
        assert_eq!(packaged, compiled, "after: {name}");
    }
    assert_eq!((base.closed(), base.errors()), (None, vec![]));
}

#[test]
fn screens_and_rows_leave_nothing_behind_and_close_with_a_new_version() {
    let package = package();
    let base = Base::load(&package).unwrap();
    let screens = base.clone();
    let app = Headless::mount(move || tour_screens::shell(move |name| screens.mount(name, Default::default())));
    assert!(app.respond(&format!("{API}/posts"), Ok((200, POSTS))));
    app.advance(0);
    let before = base.kept();
    for _ in 0..10 {
        assert!(app.select_row(1) && app.pushed_titles() == ["Post"]);
        app.advance(0);
        assert!(app.back());
        app.advance(0);
    }
    assert_eq!(base.kept(), before);
    // A screen that is open closes, since nobody could build it again.
    assert!(app.select_row(1));
    app.advance(0);
    base.swap(&package).unwrap();
    app.advance(0);
    assert_eq!((app.pushed_titles(), app.texts().last().cloned()), (vec![], Some("Loading posts…".to_string())));
    assert!(app.respond(&format!("{API}/posts"), Ok((200, POSTS))) && app.list_counts() == [2]);
}
