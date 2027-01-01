//! An app and its server together: procedures, contexts, limits and subscriptions.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::headless::{Headless, wait_for};
use crate::prelude::*;
use crate::rpc::{self, Failed, Request, Response, Service, Topic, mutation, query, query_options, subscription};

mod api {
    use crate::rpc;

    pub mod account {
        use crate::rpc;

        #[rpc::server]
        use super::context::{App, Session};

        #[rpc::query]
        pub async fn me(session: Session) -> rpc::Result<String> {
            Ok(session.user)
        }

        /// Always fails, and says why only to the log.
        #[rpc::query]
        pub async fn broken(_app: App, how: String) -> rpc::Result<u32> {
            match how.as_str() {
                "refusal" => Err(rpc::Refusal::internal("the secret of a refusal").into()),
                "panic" => panic!("the secret of a panic"),
                number => Ok(number.parse()?),
            }
        }

        pub mod sessions {
            use crate::rpc;

            #[rpc::server]
            use super::super::context::{Admin, Session};

            #[rpc::query]
            pub async fn list(session: Session) -> rpc::Result<Vec<String>> {
                Ok(vec![format!("the phone of {}", session.user)])
            }

            #[rpc::mutation]
            pub async fn revoke(admin: Admin, id: u32) -> rpc::Result<String> {
                Ok(format!("{} ends {id}", admin.name))
            }
        }
    }

    pub mod notes {
        use uxv::Uxv;

        use crate::rpc;

        #[rpc::server]
        use super::context::{App, Session};

        #[derive(Debug, Clone, PartialEq, Uxv)]
        pub struct Note {
            pub id: u32,
            pub text: String,
        }

        // Neither `Debug` nor `Clone`: nothing asks for them.
        #[derive(Uxv, rpc::Error)]
        pub enum AddError {
            Empty,
            TooLong { most: usize },
        }

        #[derive(Debug, Uxv, rpc::Error)]
        pub struct Locked {
            pub by: String,
        }

        impl std::fmt::Display for Locked {
            fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                write!(f, "{} is writing here", self.by)
            }
        }

        #[rpc::query]
        pub async fn list(
            _app: App,
            folder: String,
            newest: Option<u32>,
            word: Option<String>,
        ) -> rpc::Result<Vec<Note>> {
            Ok(vec![Note { id: newest.unwrap_or(1), text: format!("{folder} {word:?}") }])
        }

        #[rpc::query]
        pub async fn all(app: App) -> rpc::Result<Vec<Note>> {
            Ok(app.notes.lock().unwrap().clone())
        }

        #[rpc::mutation]
        pub async fn add(app: App, mut text: String) -> rpc::Result<Note, AddError> {
            text = text.trim().to_string();
            if text.is_empty() {
                return Err(AddError::Empty.into());
            }
            if text.len() > 5 {
                Err(AddError::TooLong { most: 5 })?;
            }
            let mut notes = app.notes.lock().unwrap();
            let note = Note { id: notes.len() as u32 + 1, text };
            notes.push(note.clone());
            Ok(note)
        }

        #[rpc::mutation(max_body = 1000)]
        pub async fn write(session: Session, id: u32, text: String, tags: Vec<String>) -> rpc::Result<Note> {
            let size = text.len();
            Ok(Note { id, text: format!("{size} {} {}", tags.join("+"), session.user) })
        }

        #[rpc::mutation]
        pub async fn remove(_app: App, id: u32) -> rpc::Result<()> {
            if id == 1 { Ok(()) } else { Err(rpc::Refusal::new(404, "No such note").into()) }
        }

        #[rpc::query]
        pub async fn open(_app: App) -> rpc::Result<String, Locked> {
            Err(Locked { by: "Ada".into() }.into())
        }

        #[rpc::mutation(time_limit = std::time::Duration::from_millis(50))]
        pub async fn wait(app: App) -> rpc::Result<()> {
            super::context::Endless(app.dropped).await;
            Ok(())
        }

        #[rpc::subscription]
        pub async fn added(session: Session) -> rpc::Result<rpc::Feed<Note>> {
            Ok(session.news.feed_of(move |note| !note.text.starts_with("secret") || session.user == "ada"))
        }
    }

    #[rpc::server]
    pub mod context {
        use std::sync::{Arc, Mutex};

        use super::notes::Note;
        use crate::rpc;

        type Seen = Arc<Mutex<Vec<String>>>;

        /// What the server begins with. Only `log` takes it, so every call passes there.
        #[rpc::root]
        #[derive(Clone, Default)]
        pub struct Start {
            pub seen: Seen,
            pub news: rpc::Topic<Note>,
            pub notes: Arc<Mutex<Vec<Note>>>,
            pub dropped: Arc<Mutex<bool>>,
        }

        pub struct App {
            pub seen: Seen,
            pub news: rpc::Topic<Note>,
            pub notes: Arc<Mutex<Vec<Note>>>,
            pub dropped: Arc<Mutex<bool>>,
        }

        pub struct Session {
            pub user: String,
            pub news: rpc::Topic<Note>,
        }

        pub struct Admin {
            pub name: String,
        }

        #[rpc::middleware]
        async fn log(start: Start, request: &rpc::Request, next: rpc::Next<App>) -> rpc::Response {
            let Start { seen, news, notes, dropped } = start;
            seen.lock().unwrap().push(format!("asks {}", request.url));
            let app = App { seen: seen.clone(), news, notes, dropped };
            let response = next.run(app).await;
            seen.lock().unwrap().push(format!("gets {}", response.status));
            if request.header_value("X-Closed").is_some() {
                return rpc::Refusal::new(503, "Closed for the night").into();
            }
            response.with_header("X-Seen", "yes")
        }

        #[rpc::middleware]
        async fn session(app: App, request: &rpc::Request) -> rpc::Result<Session> {
            app.seen.lock().unwrap().push("looks for a session".into());
            match request.bearer() {
                Some("panic") => panic!("the secret of a middleware"),
                Some(user) if user != "gone" => Ok(Session { user: user.to_string(), news: app.news }),
                _ => Err(rpc::Refusal::new(401, "Sign in first").into()),
            }
        }

        // It needs nothing of the request.
        #[rpc::middleware]
        async fn admin(session: Session) -> rpc::Result<Admin> {
            if session.user != "ada" {
                return Err(rpc::Refusal::new(403, "Only for admins").into());
            }
            Ok(Admin { name: session.user })
        }

        /// Never done, and says when it is dropped.
        pub struct Endless(pub Arc<Mutex<bool>>);

        impl Future for Endless {
            type Output = ();
            fn poll(self: std::pin::Pin<&mut Self>, _: &mut std::task::Context<'_>) -> std::task::Poll<()> {
                std::task::Poll::Pending
            }
        }

        impl Drop for Endless {
            fn drop(&mut self) {
                *self.0.lock().unwrap() = true;
            }
        }
    }

    rpc::router! {
        account: {
            me,
            broken,
            sessions: { list, revoke },
        },
        notes: { list, all, add, write, remove, open, wait, added },
    }
}

use api::context::Start;
use api::notes::{AddError, Note};

fn note(id: u32, text: &str) -> Note {
    Note { id, text: text.to_string() }
}

fn service() -> Service {
    api::router(Start::default())
}

fn ask_in(service: &Service, request: impl Into<Request>) -> (u16, String) {
    let response = wait_for(service.answer(request.into()));
    (response.status, response.text())
}

fn ask(request: impl Into<Request>) -> (u16, String) {
    ask_in(&service(), request)
}

fn texts() -> Vec<String> {
    Vec::new()
}

#[test]
fn the_address_of_a_procedure_is_the_way_to_it() {
    let url = |request: Request| (request.method, request.url);
    let post = |url: &str| ("POST".to_string(), url.to_string());
    assert_eq!(url(api::account::me().into()), post("/rpc/account.me"));
    assert_eq!(url(api::account::sessions::list().into()), post("/rpc/account.sessions.list"));
    assert_eq!(url(api::notes::list("a".into(), None, None).into()), post("/rpc/notes.list"));
    // Two with the same name do not get into each other's way.
    let call = api::account::sessions::list().header("Authorization", "Bearer me");
    assert_eq!(ask(call), (200, r#"["the phone of me"]"#.into()));
    assert_eq!(ask(api::notes::all()), (200, "[]".into()));
}

#[test]
fn the_server_reads_what_the_app_wrote() {
    let call = api::notes::list("a/b ó".into(), Some(7), Some("10 & 2".into()));
    assert_eq!(call.key(), r#"/rpc/notes.list {"folder":"a/b ó","newest":7,"word":"10 & 2"}"#);
    assert_eq!(ask(call), (200, r#"[{"id":7,"text":"a/b ó Some(\"10 & 2\")"}]"#.into()));
    // A word that looks like a number stays a word.
    assert!(ask(api::notes::list("a".into(), None, Some("42".into()))).1.contains("a Some"));
    let call = api::notes::write(3, "Hi".into(), vec!["x".into(), "y".into()]).header("Authorization", "Bearer me");
    assert_eq!(ask(call), (200, r#"{"id":3,"text":"2 x+y me"}"#.into()));
    assert_eq!(ask(api::notes::remove(1)), (200, "null".into()));
}

#[test]
fn anything_but_a_post_to_a_procedure_is_refused() {
    for request in [
        Request::get("/rpc/notes.all"),
        Request::put("/rpc/notes.all"),
        Request::new("OPTIONS", "/rpc/notes.all"),
        Request::get("/"),
        Request::post("/notes.all"),
        Request::post("https://example.com/other/rpc/notes.all"),
    ] {
        let response = wait_for(service().answer(request.clone()));
        assert_eq!((response.status, response.header("Allow")), (405, Some("POST")), "{request:?}");
    }
    assert_eq!(ask(Request::post("/rpc/nothing")).0, 404);
    assert_eq!(ask(Request::post("/rpc/")).0, 404);
    assert_eq!(ask(Request::post("https://example.com/rpc/notes.all?a=b")).0, 200);
}

#[test]
fn a_wrong_input_is_refused_with_a_reason() {
    let to = "/rpc/notes.remove";
    let wrong = |path: &str, code: &str, limit: &str| {
        let error = format!(r#"{{"error":"{}","issues":[{{"path":["id"],"code":"{code}"{limit}}}]}}"#, path);
        (422, error)
    };
    assert_eq!(ask(Request::post(to)), wrong("id is missing", "required", ""));
    let text = Request::post(to).body("application/json", r#"{ "id": "x" }"#);
    assert_eq!(ask(text), wrong("id is not of the type integer", "type", r#","limit":"integer""#));
    assert_eq!(ask(Request::post(to).body("application/json", "\"no\"")).0, 400);
    assert_eq!(ask(Request::post(to).body("application/json; charset=utf-8", "{")).0, 400);
    assert_eq!(ask(api::notes::remove(2)), (404, r#"{"error":"No such note"}"#.into()));
}

#[test]
fn a_form_of_another_page_is_no_call() {
    // A browser sends these without asking the server first, and with its cookies.
    for kind in ["text/plain", "application/x-www-form-urlencoded", "multipart/form-data; boundary=x"] {
        assert_eq!(ask(Request::post("/rpc/notes.remove").body(kind, r#"{"id":1}"#)).0, 415, "{kind}");
    }
}

#[test]
fn who_may_not_ask_hears_nothing_about_the_input() {
    let refused = (401, r#"{"error":"Sign in first"}"#.to_string());
    assert_eq!(ask(api::notes::write(3, "Hi".into(), vec![])), refused);
    assert_eq!(ask(Request::post("/rpc/notes.write").body("application/json", "no JSON")), refused);
    assert_eq!(ask(Request::post("/rpc/notes.added").body("application/json", "no JSON")), refused);
}

#[test]
fn the_type_of_the_context_chooses_the_middlewares() {
    let revoke = |user: &str| ask(api::account::sessions::revoke(4).header("Authorization", &format!("Bearer {user}")));
    assert_eq!(ask(api::account::sessions::revoke(4)).0, 401);
    assert_eq!(revoke("bob"), (403, r#"{"error":"Only for admins"}"#.into()));
    assert_eq!(revoke("ada"), (200, "\"ada ends 4\"".into()));
}

#[test]
fn a_middleware_with_next_sees_the_answer() {
    let start = Start::default();
    let service = api::router(start.clone());
    let response = wait_for(service.answer(api::account::me().into()));
    assert_eq!((response.status, response.header("x-seen")), (401, Some("yes")));
    wait_for(service.answer(api::notes::remove(1).into()));
    let seen = start.seen.lock().unwrap().clone();
    let first = ["asks /rpc/account.me", "looks for a session", "gets 401"];
    assert_eq!(seen, [&first[..], &["asks /rpc/notes.remove", "gets 200"]].concat());
}

#[test]
fn an_app_talks_to_its_server_in_a_test() {
    let app = Headless::mount(|| {
        let (folder, said) = (signal("work".to_string()), signal(String::new()));
        let found = query(move || api::notes::list(folder.get(), None, None));
        ux! {
            View {
                if let Load::Ready(notes) = found.get() { for note in notes { Text { text: note.text } } }
                Text { text: said }
                Button { on_click: move || folder.set("home".into()), "Home" }
                Button {
                    on_click: async move || {
                        said.set(api::notes::write(1, "x".into(), vec![]).await.unwrap_err().to_string());
                    },
                    "Write"
                }
            }
        }
    });
    assert_eq!(app.answer_from(&service()), 1);
    assert_eq!(app.texts(), ["work None", ""]);
    app.click("Home");
    app.click("Write");
    app.answer_from(&service());
    assert_eq!(app.texts(), ["home None", "Sign in first"]);
}

/// Sends one text to `add` and shows what came of it.
#[component]
fn Adding(text: String) -> impl IntoView {
    let said = signal(texts());
    let add = mutation(api::notes::add);
    ux! {
        View {
            for line in said.get() { Text { "{line}" } }
            Text { text: move || format!("{} {:?}", add.is_running().get(), add.error().map(String::from)) }
            Button {
                disabled: add.is_running(),
                on_click: move || {
                    add.run(text.clone()).then(move |result| {
                        let line = match result {
                            Ok(note) => format!("{note:?}"),
                            Err(Failed::Refused(AddError::Empty)) => "empty".into(),
                            Err(Failed::Refused(AddError::TooLong { most })) => format!("at most {most}"),
                            Err(other) => format!("other: {other}"),
                        };
                        said.update(|said| said.push(line));
                    })
                },
                "Add"
            }
        }
    }
}

fn adding(text: &str) -> Headless {
    let text = text.to_string();
    Headless::mount(move || ux! { Adding { text: text.clone() } })
}

#[test]
fn an_error_of_a_procedure_arrives_with_its_type() {
    for (text, said, error) in [
        ("Hi", r#"Note { id: 1, text: "Hi" }"#, "None"),
        ("", "empty", r#"Some("The server refused this")"#),
        ("Too long", "at most 5", r#"Some("The server refused this")"#),
    ] {
        let app = adding(text);
        app.click("Add");
        assert_eq!(app.texts(), ["true None"]);
        assert!(!app.click("Add"), "it is off while it runs");
        app.answer_from(&service());
        assert_eq!(app.texts(), [said, &format!("false {error}")]);
    }
}

#[test]
fn an_error_that_an_app_does_not_know_still_says_something() {
    let url = "/rpc/notes.add";
    let app = adding("Hi");
    app.click("Add");
    app.respond(url, Err("No connection"));
    app.click("Add");
    app.respond(url, Ok((422, r#"{"error": "Somebody else is writing here", "refused": {"Locked": {"by": "Ada"}}}"#)));
    app.click("Add");
    app.respond(url, Ok((502, "<html>")));
    let last = r#"false Some("The server answered 502")"#;
    let said = ["other: No connection", "other: Somebody else is writing here", "other: The server answered 502", last];
    assert_eq!(app.texts(), said);
}

#[test]
fn a_query_says_what_the_server_says() {
    fn shown(load: Load<String>) -> String {
        match load {
            Load::Ready(text) | Load::Failed(text) => text,
            Load::Loading => String::new(),
        }
    }
    let app = Headless::mount(|| {
        let (one, two) = (query(api::notes::open), query(api::account::me));
        ux! { View { Text { text: move || shown(one.get()) } Text { text: move || shown(two.get()) } } }
    });
    app.answer_from(&service());
    assert_eq!(app.texts(), ["Ada is writing here", "Sign in first"]);
}

#[test]
fn a_mutation_takes_any_number_of_arguments() {
    let app = Headless::mount(|| {
        let said = signal(String::new());
        let two = mutation(|id: u32, text: String| api::notes::write(id, text, vec![]));
        let three = mutation(api::notes::write);
        let none = mutation(|| api::notes::remove(1));
        let show = move |result: Result<Note, Failed<rpc::Never>>| said.set(result.unwrap().text);
        ux! {
            View {
                Text { text: said }
                Button { on_click: move || two.run((1, "a".into())).then(show), "Two" }
                Button { on_click: move || three.run((1, "ab".into(), vec!["x".into()])).then(show), "Three" }
                Button { on_click: move || none.run(()).then(move |result| said.set(format!("{result:?}"))), "None" }
                Button {
                    on_click: move || {
                        none.run(());
                    },
                    "Alone"
                }
            }
        }
    });
    http::set_header("Authorization", Some("Bearer me"));
    for (button, said) in [("Two", "1  me"), ("Three", "2 x me"), ("None", "Ok(())"), ("Alone", "Ok(())")] {
        app.click(button);
        assert_eq!(app.answer_from(&service()), 1);
        assert_eq!(app.texts(), [said]);
    }
    http::set_header("Authorization", None);
}

#[test]
fn a_mutation_goes_on_when_its_screen_closes() {
    let app = Headless::mount(|| {
        let (shown, said) = (signal(true), signal(String::new()));
        ux! {
            View {
                Text { text: said }
                if shown {
                    {
                        let add = mutation(api::notes::add);
                        let click = move || {
                            add.run("Hi".into()).then(move |result| {
                                said.set(result.map_or("no".into(), |note| note.text));
                            });
                            shown.set(false);
                        };
                        ux! { Button { on_click: click, "Add" } }
                    }
                }
            }
        }
    });
    app.click("Add");
    assert!(app.buttons().is_empty());
    app.answer_from(&service());
    assert_eq!(app.texts(), ["Hi"]);
}

#[test]
fn invalidate_takes_the_function_and_finds_every_input() {
    let app = Headless::mount(|| {
        let _one = query(|| api::notes::list("a".into(), None, None));
        let _two = query(|| api::notes::list("b".into(), Some(2), None));
        let _all = query(api::notes::all);
        let _own = crate::query::<u32>("notes", || Request::get("/notes"));
        ux! {
            View {
                Button { on_click: || invalidate(api::notes::list), "List" }
                Button { on_click: || invalidate("notes"), "Text" }
                Button { on_click: || invalidate(&String::from("notes")), "String" }
            }
        }
    });
    let sent = || app.sent_requests().into_iter().map(|request| request.url).collect::<Vec<_>>();
    app.answer_from(&service());
    let before = sent().len();
    app.click("List");
    assert_eq!(sent()[before..], ["/rpc/notes.list", "/rpc/notes.list"]);
    app.answer_from(&service());
    app.click("Text");
    assert_eq!(sent()[before + 2..], ["/notes"]);
    app.respond("/notes", Ok((200, "1")));
    app.click("String");
    assert_eq!(sent()[before + 3..], ["/notes"]);
}

#[test]
fn an_answer_can_be_changed_before_the_server_confirms_it() {
    let app = Headless::mount(|| {
        let all = query(api::notes::all);
        let first = move || set_query_data(&api::notes::all().key(), vec![note(7, "mine")]);
        ux! {
            View {
                if let Load::Ready(all) = all.get() { for note in all { Text { text: note.text } } }
                Button { on_click: first, "First" }
            }
        }
    });
    app.answer_from(&service());
    app.click("First");
    assert_eq!(app.texts(), ["mine"]);
}

#[test]
fn a_query_is_asked_again_after_a_failure_and_a_mutation_never() {
    let app = Headless::mount(|| {
        let _all = query_options(QueryOptions::new().retries(2), api::notes::all);
        let remove = mutation(api::notes::remove);
        ux! {
            Button {
                on_click: move || {
                    remove.run(1);
                },
                "Remove"
            }
        }
    });
    app.click("Remove");
    app.respond("/rpc/notes.all", Err("lost"));
    app.respond("/rpc/notes.remove", Err("lost"));
    app.advance(10_000);
    let sent: Vec<_> = app.sent_requests().into_iter().map(|request| request.url).collect();
    assert_eq!(sent, ["/rpc/notes.all", "/rpc/notes.remove", "/rpc/notes.all"]);
}

#[test]
fn an_app_from_last_month_and_a_new_server_understand_each_other() {
    /// The same names a month later: another argument, another field, and an argument less.
    mod later {
        use crate::rpc;

        pub mod notes {
            use uxv::Uxv;

            use super::App;
            use crate::rpc;

            #[derive(Uxv)]
            pub struct Note {
                pub id: u32,
                pub text: String,
                pub color: String,
            }

            #[rpc::mutation]
            pub async fn write(_app: App, id: u32, text: String, color: Option<String>) -> rpc::Result<Note> {
                Ok(Note { id, text, color: color.unwrap_or("white".into()) })
            }
        }

        #[rpc::root]
        #[derive(Clone)]
        pub struct App;

        rpc::router! { notes: { write } }
    }
    // The old app sends `tags`, which nobody reads any more, and gets a field it does not know.
    let service = later::router(later::App);
    let answer = wait_for(service.answer(api::notes::write(1, "x".into(), vec!["a".into()]).into()));
    assert_eq!(super::call::told_as_text::<Note>(&answer.text()), Ok(note(1, "x")));
    // The new app and a server that is still the old one.
    let request = later::notes::write(2, "y".into(), Some("red".into())).header("Authorization", "Bearer me");
    assert_eq!(ask(request).0, 422, "`tags` is missing: an argument that is not optional has to stay");
}

#[test]
fn nothing_internal_reaches_the_app() {
    static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
    rpc::on_server_error(|message| LOG.lock().unwrap().push(message.to_string()));
    let plain = (500, r#"{"error":"Something went wrong on the server"}"#.to_string());
    for how in ["refusal", "panic", "no number"] {
        assert_eq!(ask(api::account::broken(how.into())), plain, "{how}");
    }
    assert_eq!(ask(api::account::broken("7".into())), (200, "7".into()));
    assert_eq!(ask(api::account::me().header("Authorization", "Bearer panic")), plain);

    let log = LOG.lock().unwrap().join("\n");
    for told in [
        "the secret of a refusal",
        "/rpc/account.broken: a procedure panicked: the secret of a panic",
        "invalid digit",
        "the secret of a middleware",
    ] {
        assert!(log.contains(told), "{told} is not in the log:\n{log}");
    }
}

#[test]
fn a_procedure_that_never_ends_is_stopped() {
    let root = Start::default();
    let start = Instant::now();
    let answer = ask_in(&api::router(root.clone()), api::notes::wait());
    assert_eq!(answer, (503, r#"{"error":"The server took too long"}"#.into()));
    assert!(start.elapsed() >= Duration::from_millis(50) && start.elapsed() < Duration::from_secs(5));
    assert!(*root.dropped.lock().unwrap());
}

#[test]
fn a_body_that_is_too_large_is_refused() {
    let service = service().max_body(100);
    let long = "x".repeat(200);
    let write = |text: &str| api::notes::write(1, text.into(), vec![]).header("Authorization", "Bearer me");
    assert_eq!(ask_in(&service, api::notes::add(long.clone())).0, 413);
    assert_eq!(ask_in(&service, write(&long)), (200, r#"{"id":1,"text":"200  me"}"#.into()));
    assert_eq!(ask_in(&service, write(&"x".repeat(1000))).0, 413);
    assert_eq!((service.body_limit("/rpc/notes.add"), service.body_limit("/rpc/notes.write?a=b")), (100, 1000));
    assert_eq!(service.body_limit("/nothing"), 100);
}

#[test]
fn a_page_of_another_address_may_ask_only_if_allowed() {
    let service = service().allow_origin("https://app.example.com/");
    let from = |origin: &str| wait_for(service.answer(Request::from(api::notes::remove(1)).header("Origin", origin)));
    let allowed = |response: &Response| response.header("Access-Control-Allow-Origin").map(str::to_string);
    assert_eq!(allowed(&from("https://app.example.com")).as_deref(), Some("https://app.example.com"));
    assert_eq!(allowed(&from("https://bad.example.com")), None);
    let question = |origin: &str| {
        let question = Request::new("OPTIONS", "/rpc/notes.remove").header("Origin", origin);
        wait_for(service.answer(question.header("Access-Control-Request-Method", "POST")))
    };
    let answer = question("https://app.example.com");
    assert_eq!((answer.status, answer.header("Access-Control-Allow-Methods")), (204, Some("POST")));
    assert!(answer.header("Access-Control-Allow-Headers").unwrap().contains("Authorization"));
    assert_eq!(question("https://bad.example.com").header("Access-Control-Allow-Methods"), None);
}

#[test]
fn the_types_of_a_procedure_have_names() {
    let answer: rpc::OutputOf<api::notes::add> = note(1, "x");
    let message: rpc::OutputOf<api::notes::added> = answer.clone();
    let error: rpc::ErrorOf<api::notes::add> = AddError::Empty;
    assert_eq!(answer, message);
    assert!(matches!(error, AddError::Empty));
}

#[test]
fn a_release_build_asks_its_server_only_with_encryption() {
    use crate::platform::{not_encrypted, unencrypted};
    for fine in ["https://api.example.com/a", "http://localhost:8080/a", "http://127.0.0.1", "http://[::1]:80/"] {
        assert_eq!(not_encrypted(fine), None, "{fine}");
    }
    for bad in ["http://api.example.com/a", "HTTP://192.168.0.7:80", "http://localhost.example.com", "http://10.0.2.2"]
    {
        assert!(not_encrypted(bad).is_some(), "{bad}");
    }
    http::set_base_url("http://api.example.com");
    assert_eq!(unencrypted("http://api.example.com/a"), None, "a debug build may");
    http::set_base_url("");
}

// ---------------------------------------------------------------------------
// Subscriptions
// ---------------------------------------------------------------------------

const NEW: &str = "/rpc/notes.added";

fn sending(news: &Topic<Note>) -> Service {
    api::router(Start { news: news.clone(), ..Start::default() })
}

/// Every test has a thread of its own, and so headers of its own.
fn sign_in(user: Option<&str>) {
    http::set_header("Authorization", user.map(|user| format!("Bearer {user}")).as_deref());
}

/// Shows the texts of all notes that arrive, and "start" where they begin anew.
fn listening() -> Headless {
    sign_in(Some("bob"));
    listening_as_before()
}

fn listening_as_before() -> Headless {
    Headless::mount(|| {
        let all = signal(texts());
        let news = subscription(api::notes::added, move |note| all.update(|all| all.push(note.text)))
            .on_start(move || all.update(|all| all.push("start".into())));
        ux! {
            View {
                Text { text: move || all.get().join(" ") }
                Text { text: move || format!("{} {:?}", news.is_open(), news.error()) }
                Button { on_click: move || news.reopen(), "Again" }
            }
        }
    })
}

#[test]
fn a_subscription_misses_nothing_after_a_lost_connection() {
    let news = Topic::new();
    let (service, app) = (sending(&news), listening());
    news.send(note(0, "before"));
    assert_eq!(app.texts(), ["", "false None"]);
    app.answer_from(&service);
    assert_eq!(app.texts(), ["start", "true None"]);
    news.send(note(1, "one"));
    news.send(note(2, "zwei ąß\n\n🦀"));
    app.answer_from(&service);
    assert_eq!(app.texts()[0], "start one zwei ąß\n\n🦀");
    assert!(app.stream_lose(NEW));
    assert_eq!(app.texts()[1], "false None");
    news.send(note(3, "three"));
    app.answer_from(&service);
    assert!(!app.texts()[0].ends_with("three"), "it waits before it asks again");
    app.advance(1_000);
    news.send(note(4, "four"));
    app.answer_from(&service);
    assert_eq!(app.texts(), ["start one zwei ąß\n\n🦀 three four", "true None"]);
}

#[test]
fn a_subscription_that_missed_too_much_begins_anew() {
    let news = Topic::keeping(2);
    let (service, app) = (sending(&news), listening());
    app.answer_from(&service);
    app.stream_lose(NEW);
    for id in 0..3 {
        news.send(note(id, "lost"));
    }
    app.advance(1_000);
    app.answer_from(&service);
    news.send(note(4, "new"));
    app.answer_from(&service);
    assert_eq!(app.texts()[0], "start start new");
    // Somebody who is too slow, without a lost connection.
    for id in 0..3 {
        news.send(note(id, "much"));
    }
    app.answer_from(&service);
    assert_eq!(app.texts()[0], "start start new start");
    // Another server, or the same one started again.
    app.stream_lose(NEW);
    app.advance(1_000);
    let other = Topic::new();
    for id in 0..20 {
        other.send(note(id, "x"));
    }
    app.answer_from(&sending(&other));
    assert_eq!(app.texts()[0], "start start new start start");
}

fn open(service: &Service, user: &str) -> rpc::Reply {
    let request = Request::from(api::notes::added()).header("Authorization", &format!("Bearer {user}"));
    wait_for(service.reply(request))
}

fn next(stream: &mut rpc::Chunks) -> String {
    String::from_utf8(wait_for(stream.next()).unwrap()).unwrap()
}

#[test]
fn a_message_that_is_not_for_this_person_stays_on_the_server() {
    let news = Topic::new();
    let service = sending(&news);
    let (mut ada, mut bob) = (open(&service, "ada").stream.unwrap(), open(&service, "bob").stream.unwrap());
    assert!(next(&mut ada).starts_with("event: start\n") && next(&mut bob).starts_with("event: start\n"));
    news.send(note(1, "secret"));
    news.send(note(2, "open"));
    assert!(next(&mut ada).contains("secret"));
    let seen = next(&mut bob);
    assert!(seen.contains("open") && !seen.contains("secret"), "{seen}");
}

#[test]
fn a_subscription_that_is_refused_waits_for_the_app() {
    let news = Topic::new();
    sign_in(Some("gone"));
    let (service, app) = (sending(&news), listening_as_before());
    app.answer_from(&service);
    assert_eq!(app.texts()[1], r#"false Some("Sign in first")"#);
    app.advance(120_000);
    app.set_active(false);
    app.set_active(true);
    app.answer_from(&service);
    assert_eq!(app.native_calls().len(), 1, "asking again would not help");
    sign_in(Some("ada"));
    app.click("Again");
    app.answer_from(&service);
    assert_eq!(app.texts(), ["start", "true None"]);
}

#[test]
fn a_session_that_has_ended_does_not_listen_for_ever() {
    let news = Topic::new();
    let service = sending(&news).stream_time(Duration::from_millis(80));
    let app = listening();
    app.answer_from(&service);
    assert_eq!(app.texts()[1], "true None");
    // It ends on the server; the app has not noticed yet.
    sign_in(Some("gone"));
    std::thread::sleep(Duration::from_millis(100));
    news.send(note(1, "late"));
    app.answer_from(&service);
    app.advance(1_000);
    app.answer_from(&service);
    assert_eq!(app.texts(), ["start", r#"false Some("Sign in first")"#]);
}

#[test]
fn a_number_that_the_server_never_gave_begins_anew() {
    let service = sending(&Topic::new());
    let first = |last: &str| {
        let request = Request::from(api::notes::added()).header("Authorization", "Bearer me");
        next(&mut wait_for(service.reply(request.header("Last-Event-ID", last))).stream.unwrap())
    };
    let begun = first("nonsense");
    let id = begun.lines().find_map(|line| line.strip_prefix("id: ")).unwrap();
    assert!(!first(id).starts_with("event: start"), "this one is right");
    assert!(first(&id.replace("-0", "-999")).starts_with("event: start"));
}

#[test]
fn a_middleware_can_put_another_answer_in_the_place_of_a_stream() {
    let request = api::notes::added().header("Authorization", "Bearer me").header("X-Closed", "yes");
    let reply = wait_for(service().reply(request.into()));
    assert_eq!((reply.response.status, reply.stream.is_none()), (503, true));
}

#[test]
fn a_busy_server_is_asked_later() {
    let service = sending(&Topic::new()).max_streams(1, 2);
    let first = open(&service, "ada");
    assert!(first.stream.is_some());
    assert_eq!(open(&service, "ada").response.status, 429);
    let second = open(&service, "eve");
    assert_eq!(open(&service, "bob").response.status, 503);
    let app = listening();
    app.answer_from(&service);
    assert_eq!(app.texts()[1], "false None");
    drop((first, second));
    app.advance(1_000);
    app.answer_from(&service);
    assert_eq!(app.texts()[1], "true None");
}

#[test]
fn a_subscription_wakes_who_waits_and_closes_with_its_screen() {
    let news = Topic::new();
    let service = sending(&news);
    let mut stream = open(&service, "me").stream.unwrap();
    wait_for(stream.next());
    let sender = news.clone();
    let sending = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        sender.send(note(1, "from another thread"));
    });
    assert!(next(&mut stream).contains("from another thread"));
    sending.join().unwrap();

    sign_in(Some("bob"));
    let app = Headless::mount(|| {
        let shown = signal(true);
        ux! {
            View {
                if shown {
                    {
                        subscription(api::notes::added, |_| {});
                        ux! { Text { "On" } }
                    }
                }
                Button { on_click: move || shown.set(false), "Leave" }
            }
        }
    });
    app.answer_from(&service);
    app.click("Leave");
    assert!(!app.stream_lose(NEW));
    app.advance(60_000);
    assert_eq!(app.native_calls().len(), 1);
    let call = api::notes::added().header("Authorization", "Bearer me");
    assert_eq!(ask_in(&service, call).0, 500, "`answer` cannot give a stream");
}

#[test]
fn a_service_answers_on_many_threads() {
    let service = Arc::new(service());
    let asking: Vec<_> = (0..8)
        .map(|_| {
            let service = service.clone();
            std::thread::spawn(move || ask_in(&service, api::notes::remove(1)).0)
        })
        .collect();
    assert!(asking.into_iter().all(|thread| thread.join().unwrap() == 200));
}

/// The rules of the input run on the server, by themselves and before the procedure, and the app gets all mistakes.
#[test]
fn the_server_checks_the_rules_and_the_app_hears_what_is_wrong_where() {
    mod shop {
        use uxv::Uxv;

        use crate::rpc;

        #[derive(Clone, Uxv)]
        pub struct Order {
            #[uxv(email)]
            pub email: String,
            #[uxv(min = 1)]
            pub lines: Vec<Line>,
        }

        #[derive(Clone, Uxv)]
        #[uxv(in = Order)]
        pub struct Line {
            #[uxv(min = 1, rule = is_new)]
            pub product: u32,
        }

        fn is_new(product: &u32, order: &Order, place: &uxv::Place) -> bool {
            !order.lines[..place.index()].iter().any(|line| line.product == *product)
        }

        #[rpc::root]
        #[derive(Clone)]
        pub struct App;

        #[rpc::mutation]
        pub async fn order(_app: App, order: Order, #[allow(unused)] note: Option<String>) -> rpc::Result<Order> {
            assert!(order.lines.len() < 3, "the procedure runs only for an order that is right");
            Ok(order)
        }

        /// The data of the server may be older than its rules.
        #[rpc::query]
        pub async fn first(_app: App) -> rpc::Result<Order> {
            Ok(Order { email: "none".into(), lines: vec![] })
        }

        rpc::router! { order, first }
    }
    let service = shop::router(shop::App);
    let send = |email: &str, products: &[u32]| {
        let lines = products.iter().map(|product| shop::Line { product: *product }).collect();
        let order = shop::Order { email: email.into(), lines };
        let result = signal(None);
        let app = Headless::mount(move || {
            let order = order.clone();
            shop::order(order, None).send(move |answer| result.set(Some(answer.map(|order| order.lines.len()))));
            ux! { View {} }
        });
        app.answer_from(&service);
        result.get().unwrap()
    };
    assert_eq!(send("a@b.pl", &[1, 2]), Ok(2));
    let Err(Failed::Invalid(errors)) = send("ada", &[1, 2, 1, 0]) else { panic!("the server takes a wrong order") };
    let said = "order.lines[3].product is less than 1, order.email is not of the form email, \
                order.lines[2].product is refused by the rule `is_new`";
    assert_eq!(errors.to_string(), said);
    // An answer is shown, whatever the rules for the input say.
    let found = signal(None);
    let app = Headless::mount(move || {
        shop::first().send(move |answer| found.set(answer.ok().map(|order| order.email)));
        ux! { View {} }
    });
    app.answer_from(&service);
    assert_eq!(found.get().as_deref(), Some("none"));
}

/// Waits once, as for a database.
async fn later() {
    let mut is_first = true;
    std::future::poll_fn(|context| {
        if std::mem::take(&mut is_first) {
            context.waker().wake_by_ref();
            return std::task::Poll::Pending;
        }
        std::task::Poll::Ready(())
    })
    .await;
}

/// Rules that ask the server, in a list and in types that contain each other, with everything that such a rule can get.
#[test]
fn rules_ask_the_server_before_the_procedure_runs() {
    mod shop {
        use uxv::Uxv;

        use crate::rpc;

        #[derive(Clone, Uxv)]
        pub struct Order {
            #[uxv(email, server = is_new)]
            pub email: String,
            #[uxv(min = 1)]
            pub lines: Vec<Line>,
            #[uxv(server = is_yours)]
            pub coupon: Option<String>,
            pub thread: Option<Thread>,
        }

        #[derive(Clone, Uxv)]
        #[uxv(in = Order)]
        pub struct Line {
            pub product: u32,
            #[uxv(min = 1, server = is_in_stock(product), server = is_not_too_much)]
            pub count: u32,
        }

        /// A thread has answers, and an answer a thread.
        #[derive(Clone, Uxv)]
        pub struct Thread {
            #[uxv(server = is_polite)]
            pub text: String,
            pub answers: Vec<Answer>,
        }

        #[derive(Clone, Uxv)]
        #[uxv(in = Thread)]
        pub struct Answer {
            #[uxv(server = is_another)]
            pub text: String,
            pub threads: Vec<Thread>,
        }

        #[derive(Uxv, rpc::Error)]
        pub enum StockError {
            SoldOut,
            Left { count: u32 },
        }

        impl std::fmt::Display for StockError {
            fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                match self {
                    StockError::SoldOut => f.write_str("This is sold out"),
                    StockError::Left { count } => write!(f, "Only {count} are left"),
                }
            }
        }

        /// With a field beside it, the whole and the place.
        #[rpc::server]
        async fn is_in_stock(
            count: &u32,
            product: &u32,
            order: &Order,
            place: &uxv::Place,
            app: &App,
        ) -> Result<(), StockError> {
            app.asked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            assert_eq!(order.lines[place.index()].product, *product);
            super::later().await;
            match app.stock.get(*product as usize) {
                None | Some(0) => Err(StockError::SoldOut),
                Some(left) if left < count => Err(StockError::Left { count: *left }),
                Some(_) => Ok(()),
            }
        }

        /// The database can fail, and that is no mistake of the user.
        #[rpc::server]
        async fn is_not_too_much(count: &u32, _: &App) -> rpc::Result<bool> {
            if *count == 99 {
                "the secret of a rule".parse::<u32>()?;
            }
            Ok(*count < 50)
        }

        #[rpc::server]
        async fn is_new(email: &str, _: &App) -> Result<(), String> {
            if email == "ada@b.pl" { Err("Somebody has this address".into()) } else { Ok(()) }
        }

        #[rpc::server]
        async fn is_yours(coupon: &str, session: &Session) -> bool {
            coupon.starts_with(&session.user)
        }

        #[rpc::server]
        async fn is_polite(text: &String, _: &App) -> bool {
            text != "!"
        }

        #[rpc::server]
        async fn is_another(text: &str, thread: &Thread, _: &App) -> bool {
            text != thread.text
        }

        #[rpc::root]
        #[derive(Clone)]
        pub struct App {
            pub stock: Vec<u32>,
            pub asked: std::sync::Arc<std::sync::atomic::AtomicUsize>,
        }

        /// Threads cannot share it, which matters only to a rule that asks for it.
        pub struct Alone(pub std::cell::Cell<u32>);

        pub struct Session {
            pub user: String,
        }

        #[rpc::middleware]
        async fn session(_: App) -> rpc::Result<Session> {
            Ok(Session { user: "ada".into() })
        }

        #[rpc::middleware]
        async fn alone(_: App) -> rpc::Result<Alone> {
            Ok(Alone(std::cell::Cell::new(1)))
        }

        #[rpc::mutation]
        pub async fn order(_session: Session, order: Order) -> rpc::Result<u32> {
            Ok(order.lines.len() as u32)
        }

        #[rpc::mutation(max_rules = 3)]
        pub async fn thread(alone: Alone, thread: Thread) -> rpc::Result<u32> {
            Ok(alone.0.get() + thread.answers.len() as u32)
        }

        /// A part alone: nobody asks the rules that read the order.
        #[rpc::mutation]
        pub async fn line(_app: App, line: Line) -> rpc::Result<u32> {
            Ok(line.count)
        }

        rpc::router! { order, thread, line }
    }
    let app = shop::App { stock: vec![0, 5, 60, 100], asked: Arc::default() };
    let asked = app.asked.clone();
    let service = shop::router(app);
    let ask = |request: Request| {
        let response = wait_for(service.answer(request));
        (response.status, response.text())
    };
    let order = |email: &str, lines: &[(u32, u32)], coupon: Option<&str>| shop::Order {
        email: email.into(),
        lines: lines.iter().map(|(product, count)| shop::Line { product: *product, count: *count }).collect(),
        coupon: coupon.map(Into::into),
        thread: None,
    };
    let errors = |answer: (u16, String)| {
        assert_eq!(answer.0, 422, "{answer:?}");
        uxv::Json::parse(&answer.1).unwrap().get("error").and_then(uxv::Json::as_text).unwrap().to_string()
    };
    assert_eq!(ask(shop::order(order("bo@b.pl", &[(1, 5)], Some("ada-10"))).into()), (200, "1".into()));
    assert_eq!(asked.swap(0, std::sync::atomic::Ordering::Relaxed), 1);

    // All mistakes at once, each in its place and with the words of the rule.
    let wrong = shop::order(order("ada@b.pl", &[(1, 1), (1, 7), (0, 1), (2, 55)], Some("bo-10")));
    let said = errors(ask(wrong.into()));
    for part in [
        "order.email: Somebody has this address",
        "order.lines[1].count: Only 5 are left",
        "order.lines[2].count: This is sold out",
        "order.lines[3].count is refused by the rule `is_not_too_much`",
        "order.coupon is refused by the rule `is_yours`",
    ] {
        assert!(said.contains(part), "{part} is not in {said}");
    }
    assert_eq!(said.matches("order.").count(), 5, "{said}");

    // Nobody asks the server about something that is wrong without it.
    asked.store(0, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(errors(ask(shop::order(order("ada", &[(0, 1)], None)).into())), "order.email is not of the form email");
    assert_eq!(asked.load(std::sync::atomic::Ordering::Relaxed), 0);

    // A rule that fails says nothing about the input, and nothing internal.
    let failed = ask(shop::order(order("bo@b.pl", &[(3, 99)], None)).into());
    assert_eq!(failed, (500, r#"{"error":"Something went wrong on the server"}"#.into()));

    let thread = |text: &str, answers: &[&str]| shop::Thread {
        text: text.into(),
        answers: answers
            .iter()
            .map(|text| shop::Answer {
                text: text.to_string(),
                threads: vec![shop::Thread { text: "!".into(), answers: vec![] }],
            })
            .collect(),
    };
    let said = errors(ask(shop::thread(thread("a", &["a"])).into()));
    for part in ["thread.answers[0].text is refused by the rule `is_another`", "thread.answers[0].threads[0].text is"] {
        assert!(said.contains(part), "{said}");
    }
    assert_eq!(errors(ask(shop::thread(thread("a", &["b", "c"])).into())), "This is too much at once: over 3 checks");
    assert_eq!(ask(shop::line(shop::Line { product: 0, count: 9 }).into()).0, 200);
    assert!(errors(ask(shop::line(shop::Line { product: 0, count: 50 }).into())).contains("is_not_too_much"));
}
