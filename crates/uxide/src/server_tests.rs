//! An app and its server together: endpoints, layers, limits and streams.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::headless::{Headless, wait_for};
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    id: u32,
    text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NoteError {
    Taken,
    TooLong { most: usize },
}

#[crate::endpoint(GET, "/folders/{folder}/notes")]
pub fn notes(folder: String, newest: Option<u32>, word: Option<String>) -> Vec<Note>;

#[crate::endpoint(POST, "/notes/{id}")]
pub fn write(id: u32, text: String, tags: Vec<String>) -> Note;

#[crate::endpoint(DELETE, "/notes/{id}")]
pub fn remove(id: u32);

#[crate::endpoint(POST, "/notes")]
pub fn add(text: String) -> Result<Note, NoteError>;

#[crate::endpoint(STREAM, "/notes/new")]
pub fn new_notes() -> Note;

#[derive(Clone, Debug, PartialEq)]
struct Session {
    user: String,
}

async fn require_session<C>(_: C, request: &Request, next: Next<Session>) -> Response {
    match request.bearer() {
        Some(user) if user != "gone" => next.run(Session { user: user.to_string() }).await,
        _ => Refusal::new(401, "Sign in first").into(),
    }
}

fn note(id: u32, text: &str) -> Note {
    Note { id, text: text.to_string() }
}

fn service() -> Service {
    let public = Layer::new();
    let signed_in = public.step(require_session);
    Service::new()
        .on(notes::serve_in(&public, async |(), folder, newest, word| {
            Ok(vec![Note { id: newest.unwrap_or(1), text: format!("{folder} {word:?}") }])
        }))
        .on(write::serve_in(&signed_in, async |session, id, text, tags: Vec<String>| {
            Ok(Note { id, text: format!("{text} {} {}", tags.join("+"), session.user) })
        }))
        .on(remove::serve_in(
            &public,
            async |(), id| {
                if id == 1 { Ok(()) } else { Err(Refusal::new(404, "No such note")) }
            },
        ))
        .on(add::serve_in(&public, async |(), text| {
            Ok(match text.len() {
                0 => Err(NoteError::Taken),
                1..=5 => Ok(Note { id: 9, text }),
                _ => Err(NoteError::TooLong { most: 5 }),
            })
        }))
}

fn ask_in(service: &Service, request: impl Into<Request>) -> (u16, String) {
    let response = wait_for(service.answer(request.into()));
    (response.status, response.text())
}

fn ask(request: impl Into<Request>) -> (u16, String) {
    ask_in(&service(), request)
}

#[test]
fn the_server_reads_what_the_app_wrote() {
    let call = notes("a/b ó".into(), Some(7), Some("10 & 2".into()));
    assert_eq!(call.key(), "/folders/a%2Fb%20%C3%B3/notes?newest=7&word=10%20%26%202");
    assert_eq!(ask(call), (200, r#"[{"id":7,"text":"a/b ó Some(\"10 & 2\")"}]"#.into()));
    // A word that looks like a number stays a word.
    assert!(ask(notes("a".into(), None, Some("42".into()))).1.contains("a Some"));
    let call = write(3, "Hi".into(), vec!["x".into(), "y".into()]).header("Authorization", "Bearer me");
    assert_eq!(ask(call), (200, r#"{"id":3,"text":"Hi x+y me"}"#.into()));
    assert_eq!(ask(remove(1)), (200, "null".into()));
}

#[test]
fn a_wrong_request_is_refused_with_a_reason() {
    assert_eq!(ask(Request::get("/nothing")).0, 404);
    assert_eq!(ask(Request::delete("https://example.com/notes/x")).0, 400);
    assert_eq!(ask(Request::post("/notes/1").json(&"no").header("Authorization", "Bearer me")).0, 400);
    assert_eq!(ask(remove(2)), (404, r#"{"error":"No such note"}"#.into()));
}

#[test]
fn who_may_not_ask_hears_nothing_about_the_arguments() {
    let refused = (401, r#"{"error":"Sign in first"}"#.to_string());
    assert_eq!(ask(write(3, "Hi".into(), vec![])), refused);
    assert_eq!(ask(Request::post("/notes/x").body("text/plain", "no JSON")), refused);
}

#[test]
#[allow(deprecated)]
fn endpoints_without_a_layer_still_work() {
    let service = Service::new().on(remove::serve(async |_| Ok(()))).on(write::serve_with(
        async |request: Request, id, text, _| match request.header_value("authorization") {
            Some(_) => Ok(Note { id, text }),
            None => Err(Refusal::new(401, "Sign in first")),
        },
    ));
    assert_eq!(ask_in(&service, remove(1)).0, 200);
    assert_eq!(ask_in(&service, write(1, "x".into(), vec![])).0, 401);
    let call = write(1, "x".into(), vec![]).header("Authorization", "me");
    assert_eq!(ask_in(&service, call), (200, r#"{"id":1,"text":"x"}"#.into()));
}

#[test]
fn steps_run_in_their_order_and_see_the_answer() {
    type Seen = Arc<Mutex<Vec<String>>>;
    async fn log(seen: Seen, request: &Request, next: Next<Seen>) -> Response {
        seen.lock().unwrap().push(format!("asks {}", request.url));
        let response = next.run(seen.clone()).await;
        seen.lock().unwrap().push(format!("gets {}", response.status));
        response.with_header("X-Seen", "yes")
    }
    async fn name(seen: Seen, _: &Request, next: Next<(Seen, &'static str)>) -> Result<Response, Refusal> {
        seen.lock().unwrap().push("names".into());
        "7".parse::<u32>()?;
        Ok(next.run((seen, "Ada")).await)
    }
    let seen = Seen::default();
    let layer = Layer::with(seen.clone()).step(log).step(name);
    let service = Service::new().on(remove::serve_in(&layer, async |(seen, name): (Seen, &str), id| {
        seen.lock().unwrap().push(format!("{name} removes {id}"));
        Ok(())
    }));
    let response = wait_for(service.answer(remove(4).into()));
    assert_eq!(response.header("x-seen"), Some("yes"));
    assert_eq!(*seen.lock().unwrap(), ["asks /notes/4", "names", "Ada removes 4", "gets 200"]);
}

#[test]
fn an_app_talks_to_its_server_in_a_test() {
    let app = Headless::mount(|| {
        let (folder, said) = (signal("work".to_string()), signal(String::new()));
        let found = query_endpoint(move || notes(folder.get(), None, None));
        ux! {
            View {
                if let Load::Ready(notes) = found.get() { for note in notes { Text { text: note.text } } }
                Text { text: said }
                Button { on_click: move || folder.set("home".into()), "Home" }
                Button {
                    on_click: async move || said.set(write(1, "x".into(), vec![]).await.unwrap_err()),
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
fn adding(text: &'static str) -> Headless {
    let app = Headless::mount(move || {
        let said = signal(String::new());
        ux! {
            View {
                Text { text: said }
                Button { on_click: async move || said.set(format!("{:?}", add(text.into()).await)), "Add" }
            }
        }
    });
    app.click("Add");
    app
}

#[test]
fn an_error_of_the_description_arrives_with_its_type() {
    for (text, said) in [
        ("Hi", r#"Ok(Note { id: 9, text: "Hi" })"#),
        ("", "Err(Refused(Taken))"),
        ("Too long", "Err(Refused(TooLong { most: 5 }))"),
    ] {
        let app = adding(text);
        app.answer_from(&service());
        assert_eq!(app.texts(), [said]);
    }
    let app = adding("Hi");
    app.respond("/notes", Err("No connection"));
    assert_eq!(app.texts(), [r#"Err(Other("No connection"))"#]);
}

#[test]
fn an_error_that_an_old_app_does_not_know_still_says_something() {
    /// What the server has a month later.
    mod later {
        use super::*;
        #[derive(Debug, Serialize, Deserialize)]
        pub enum NoteError {
            Locked,
        }
        impl std::fmt::Display for NoteError {
            fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("Somebody else is writing here")
            }
        }
        #[crate::endpoint(POST, "/notes")]
        pub fn add(text: String) -> Result<Note, NoteError>;
    }
    let service =
        Service::new().on(later::add::serve_in(&Layer::new(), async |(), _| Ok(Err(later::NoteError::Locked))));
    let app = adding("Hi");
    app.answer_from(&service);
    assert_eq!(app.texts(), [r#"Err(Other("Somebody else is writing here"))"#]);
}

#[test]
fn an_app_from_last_month_and_a_new_server_understand_each_other() {
    /// The same address a month later: another argument, another field, and an
    /// argument less.
    mod later {
        use super::*;
        #[derive(Serialize, Deserialize)]
        pub struct Note {
            pub id: u32,
            pub text: String,
            pub color: String,
            #[serde(default)]
            pub stars: u32,
        }
        #[crate::endpoint(POST, "/notes/{id}")]
        pub fn write(id: u32, text: String, color: Option<String>) -> Note;
        #[crate::endpoint(GET, "/folders/{folder}/notes")]
        pub fn notes(folder: String, word: Option<String>, most: Option<u32>) -> Vec<Note>;
    }
    let public = Layer::new();
    let service = Service::new()
        .on(later::write::serve_in(&public, async |(), id, text, color: Option<String>| {
            Ok(later::Note { id, text, color: color.unwrap_or("white".into()), stars: 0 })
        }))
        .on(later::notes::serve_in(&public, async |(), folder, _, most: Option<u32>| {
            Ok(vec![later::Note { id: most.unwrap_or(3), text: folder, color: "red".into(), stars: 0 }])
        }));
    // The old app sends `tags`, which nobody reads any more, and gets a field it does not know.
    let answer = wait_for(service.answer(write(1, "x".into(), vec!["a".into()]).into()));
    assert_eq!(answer.json::<Note>(), Ok(note(1, "x")));
    let answer = wait_for(service.answer(notes("home".into(), Some(7), None).into()));
    assert_eq!(answer.json::<Vec<Note>>(), Ok(vec![note(3, "home")]));
    // The new app and a server that is still the old one.
    let request = later::write(2, "y".into(), Some("red".into())).header("Authorization", "Bearer me");
    assert_eq!(ask(request).0, 400, "`tags` is missing: an argument that is not optional has to stay");
}

#[test]
fn nothing_internal_reaches_the_app() {
    #[derive(Debug)]
    struct Unwritable;
    impl Serialize for Unwritable {
        fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
            Err(serde::ser::Error::custom("the secret"))
        }
    }
    impl<'de> Deserialize<'de> for Unwritable {
        fn deserialize<D: serde::Deserializer<'de>>(_: D) -> Result<Self, D::Error> {
            Ok(Unwritable)
        }
    }
    #[crate::endpoint(GET, "/broken")]
    fn broken() -> Unwritable;
    async fn panics(_: (), _: &Request, _: Next<()>) -> Response {
        panic!("the secret in a step")
    }

    static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
    crate::on_server_error(|message| LOG.lock().unwrap().push(message.to_string()));
    let public = Layer::new();
    let service = Service::new()
        .on(broken::serve_in(&public, async |()| Ok(Unwritable)))
        .on(notes::serve_in(&public, async |(), folder: String, _, _| {
            folder.parse::<u32>()?;
            Err(Refusal::internal("the secret"))
        }))
        .on(remove::serve_in(&public, async |(), id| if id == 0 { panic!("the secret of {id}") } else { Ok(()) }))
        .on(add::serve_in(&public.step(panics), async |(), _| Err(Refusal::new(500, "never"))));
    let plain = (500, r#"{"error":"Something went wrong on the server"}"#.to_string());
    assert_eq!(ask_in(&service, broken()), plain);
    assert_eq!(ask_in(&service, notes("x".into(), None, None)), plain);
    assert_eq!(ask_in(&service, notes("7".into(), None, None)), plain);
    assert_eq!(ask_in(&service, remove(0)), plain);
    assert_eq!(ask_in(&service, add("x".into())), plain);
    assert_eq!(ask_in(&service, remove(1)).0, 200, "the others go on");

    let log = LOG.lock().unwrap().join("\n");
    for told in ["the secret\n", "invalid digit", "DELETE /notes/0: a handler panicked: the secret of 0"] {
        assert!(log.contains(told), "{told} is not in the log:\n{log}");
    }
}

/// Never done, and says when it is dropped.
struct Endless(Arc<Mutex<bool>>);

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

#[test]
fn a_handler_that_never_ends_is_stopped() {
    let dropped = Arc::new(Mutex::new(false));
    let layer = Layer::with(dropped.clone());
    let slow = remove::serve_in(&layer, async |dropped, _| {
        Endless(dropped).await;
        Ok(())
    });
    let service = Service::new().on(slow).time_limit(Duration::from_millis(50));
    let start = Instant::now();
    assert_eq!(ask_in(&service, remove(1)), (503, r#"{"error":"The server took too long"}"#.into()));
    assert!(start.elapsed() >= Duration::from_millis(50) && start.elapsed() < Duration::from_secs(5));
    assert!(*dropped.lock().unwrap());
}

#[test]
fn a_body_that_is_too_large_is_refused() {
    let public = Layer::new();
    let large = write::serve_in(&public, async |(), id, text: String, _| Ok(note(id, &text.len().to_string())));
    let small = add::serve_in(&public, async |(), text| Ok(Ok(Note { id: 1, text })));
    let inner = Service::new().on(large.max_body(1000)).on(small).max_body(100);
    let service = Service::new().merge(inner);
    let long = "x".repeat(200);
    assert_eq!(ask_in(&service, add(long.clone())).0, 413);
    assert_eq!(ask_in(&service, write(1, long, vec![])), (200, r#"{"id":1,"text":"200"}"#.into()));
    assert_eq!(ask_in(&service, write(1, "x".repeat(1000), vec![])).0, 413);
    assert_eq!((service.body_limit("POST", "/notes"), service.body_limit("POST", "/notes/7?a=b")), (100, 1000));
    assert_eq!(service.body_limit("POST", "/nothing"), 1024 * 1024);
}

#[test]
fn groups_come_together_in_one_service() {
    #[crate::endpoint(GET, "/users/{name}")]
    fn user(name: String) -> String;
    #[crate::endpoint(GET, "/users/me")]
    fn me() -> String;
    let public = Layer::new();
    // The one with the value first: the written address still wins.
    let users = Service::new()
        .on(user::serve_in(&public, async |(), name| Ok(name)))
        .on(me::serve_in(&public.step(require_session), async |session| Ok(session.user)));
    let service = Service::new().merge(service()).nest("/admin", users);
    assert_eq!(ask_in(&service, Request::get("/admin/users/ada")), (200, "\"ada\"".into()));
    assert_eq!(ask_in(&service, Request::get("/admin/users/me")).0, 401);
    assert_eq!(ask_in(&service, Request::get("/users/ada")).0, 404);
    assert_eq!(ask_in(&service, remove(1)).0, 200);
}

#[test]
#[should_panic(expected = "two handlers for DELETE /notes/{number}")]
fn two_handlers_for_one_address_are_a_mistake() {
    #[crate::endpoint(DELETE, "/notes/{number}")]
    fn forget(number: u32);
    let _ = service().on(forget::serve_in(&Layer::new(), async |(), _| Ok(())));
}

#[test]
fn a_page_of_another_address_may_ask_only_if_allowed() {
    let service = service().allow_origin("https://app.example.com/");
    let from = |origin: &str| wait_for(service.answer(Request::from(remove(1)).header("Origin", origin)));
    let allowed = |response: &Response| response.header("Access-Control-Allow-Origin").map(str::to_string);
    assert_eq!(allowed(&from("https://app.example.com")).as_deref(), Some("https://app.example.com"));
    assert_eq!(allowed(&from("https://bad.example.com")), None);
    let question = Request::new("OPTIONS", "/notes/1")
        .header("Origin", "https://app.example.com")
        .header("Access-Control-Request-Method", "DELETE");
    let answer = wait_for(service.answer(question));
    assert_eq!(answer.status, 204);
    assert!(answer.header("Access-Control-Allow-Headers").unwrap().contains("Authorization"));
}

#[test]
fn a_query_says_what_the_server_says() {
    #[derive(Debug, Serialize, Deserialize)]
    enum Why {
        Private,
    }
    #[crate::endpoint(GET, "/secret")]
    fn secret() -> Result<String, Why>;
    #[crate::endpoint(GET, "/gone")]
    fn gone() -> String;
    fn shown(load: Load<String>) -> String {
        match load {
            Load::Ready(text) | Load::Failed(text) => text,
            Load::Loading => String::new(),
        }
    }
    let app = Headless::mount(|| {
        let (one, two) = (query_endpoint(secret), query_endpoint(gone));
        ux! { View { Text { text: move || shown(one.get()) } Text { text: move || shown(two.get()) } } }
    });
    let public = Layer::new();
    app.answer_from(
        &Service::new()
            .on(secret::serve_in(&public, async |()| Ok(Err(Why::Private))))
            .on(gone::serve_in(&public, async |()| Err(Refusal::new(410, "This is gone")))),
    );
    assert_eq!(app.texts(), ["The server refused this", "This is gone"]);
}

#[test]
fn only_a_get_is_sent_again_by_itself() {
    #[crate::endpoint(POST, "/search")]
    fn search(word: String) -> u32;
    let app = Headless::mount(|| {
        let options = QueryOptions::new().retries(2);
        let _found = query_endpoint_with(options, || notes("a".into(), None, None));
        let _other = query_endpoint_with(options, || search("a".into()));
        ux! { View {} }
    });
    app.respond("/folders/a/notes", Err("lost"));
    app.respond("/search", Err("lost"));
    app.advance(10_000);
    let sent: Vec<_> = app.sent_requests().into_iter().map(|request| request.method).collect();
    assert_eq!(sent, ["GET", "POST", "GET"]);
}

#[test]
fn the_types_of_an_endpoint_have_names() {
    let answer: AnswerOf<add> = note(1, "x");
    let error: ErrorOf<add> = NoteError::Taken;
    let message: AnswerOf<new_notes> = answer.clone();
    assert_eq!((answer, error), (message, NoteError::Taken));
    assert_eq!((add::METHOD, add::PATH), ("POST", "/notes"));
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
// Streams
// ---------------------------------------------------------------------------

const NEW: &str = "/notes/new";

fn streaming(topic: &Topic<Note>) -> Service {
    let signed_in = Layer::with(topic.clone()).step(with_topic);
    async fn with_topic(topic: Topic<Note>, request: &Request, next: Next<(Topic<Note>, String)>) -> Response {
        match request.bearer() {
            Some("gone") => Refusal::new(401, "Sign in again").into(),
            user => next.run((topic, user.unwrap_or_default().to_string())).await,
        }
    }
    Service::new().on(new_notes::serve_in(&signed_in, async |(topic, user): (Topic<Note>, String)| {
        Ok(topic.feed_of(move |note| !note.text.starts_with("secret") || user == "ada"))
    }))
}

/// Shows the texts of all notes that arrive, and "start" where they begin anew.
fn listening() -> Headless {
    Headless::mount(|| {
        let all = signal(Vec::<String>::new());
        let stream = stream_endpoint(new_notes, move |note| all.update(|all| all.push(note.text)))
            .on_start(move || all.update(|all| all.push("start".into())));
        ux! {
            View {
                Text { text: move || all.get().join(" ") }
                Text { text: move || format!("{} {:?}", stream.is_open(), stream.error()) }
                Button { on_click: move || stream.reopen(), "Again" }
            }
        }
    })
}

#[test]
fn a_stream_misses_nothing_after_a_lost_connection() {
    let topic = Topic::new();
    let (service, app) = (streaming(&topic), listening());
    topic.send(note(0, "before"));
    assert_eq!(app.texts(), ["", "false None"]);
    app.answer_from(&service);
    assert_eq!(app.texts(), ["start", "true None"]);
    topic.send(note(1, "one"));
    topic.send(note(2, "zwei ąß\n\n🦀"));
    app.answer_from(&service);
    assert_eq!(app.texts()[0], "start one zwei ąß\n\n🦀");
    assert!(app.stream_lose(NEW));
    assert_eq!(app.texts()[1], "false None");
    topic.send(note(3, "three"));
    app.answer_from(&service);
    assert!(!app.texts()[0].ends_with("three"), "it waits before it asks again");
    app.advance(1_000);
    topic.send(note(4, "four"));
    app.answer_from(&service);
    assert_eq!(app.texts(), ["start one zwei ąß\n\n🦀 three four", "true None"]);
}

#[test]
fn a_stream_that_missed_too_much_begins_anew() {
    let topic = Topic::keeping(2);
    let (service, app) = (streaming(&topic), listening());
    app.answer_from(&service);
    app.stream_lose(NEW);
    for id in 0..3 {
        topic.send(note(id, "lost"));
    }
    app.advance(1_000);
    app.answer_from(&service);
    topic.send(note(4, "new"));
    app.answer_from(&service);
    assert_eq!(app.texts()[0], "start start new");
    // Somebody who is too slow, without a lost connection.
    for id in 0..3 {
        topic.send(note(id, "much"));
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
    app.answer_from(&streaming(&other));
    assert_eq!(app.texts()[0], "start start new start start");
}

#[test]
fn a_message_that_is_not_for_this_person_stays_on_the_server() {
    let topic = Topic::new();
    let service = streaming(&topic);
    let open = |user: &str| {
        let request = Request::from(new_notes()).header("Authorization", &format!("Bearer {user}"));
        wait_for(service.reply(request)).stream.unwrap()
    };
    let (mut ada, mut bob) = (open("ada"), open("bob"));
    let read = |stream: &mut crate::feeds::Chunks| String::from_utf8(wait_for(stream.next()).unwrap()).unwrap();
    assert!(read(&mut ada).starts_with("event: start\n") && read(&mut bob).starts_with("event: start\n"));
    topic.send(note(1, "secret"));
    topic.send(note(2, "open"));
    assert!(read(&mut ada).contains("secret"));
    let seen = read(&mut bob);
    assert!(seen.contains("open") && !seen.contains("secret"), "{seen}");
}

#[test]
fn a_stream_that_is_refused_waits_for_the_app() {
    let topic = Topic::new();
    http::set_header("Authorization", Some("Bearer gone"));
    let (service, app) = (streaming(&topic), listening());
    app.answer_from(&service);
    assert_eq!(app.texts()[1], r#"false Some("Sign in again")"#);
    app.advance(120_000);
    app.set_active(false);
    app.set_active(true);
    app.answer_from(&service);
    assert_eq!(app.native_calls().len(), 1, "asking again would not help");
    http::set_header("Authorization", Some("Bearer ada"));
    app.click("Again");
    app.answer_from(&service);
    assert_eq!(app.texts(), ["start", "true None"]);
    http::set_header("Authorization", None);
}

#[test]
fn a_session_that_has_ended_does_not_listen_for_ever() {
    let topic = Topic::new();
    let service = streaming(&topic).stream_time(Duration::from_millis(80));
    http::set_header("Authorization", Some("Bearer ada"));
    let app = listening();
    app.answer_from(&service);
    assert_eq!(app.texts()[1], "true None");
    // It ends on the server; the app has not noticed yet.
    http::set_header("Authorization", Some("Bearer gone"));
    std::thread::sleep(Duration::from_millis(100));
    topic.send(note(1, "late"));
    app.answer_from(&service);
    app.advance(1_000);
    app.answer_from(&service);
    assert_eq!(app.texts(), ["start", r#"false Some("Sign in again")"#]);
    http::set_header("Authorization", None);
}

#[test]
fn a_number_that_the_server_never_gave_begins_anew() {
    let topic = Topic::new();
    let service = streaming(&topic);
    let first = |last: &str| {
        let request = Request::from(new_notes()).header("Last-Event-ID", last);
        let mut stream = wait_for(service.reply(request)).stream.unwrap();
        String::from_utf8(wait_for(stream.next()).unwrap()).unwrap()
    };
    let begun = first("nonsense");
    let id = begun.lines().find_map(|line| line.strip_prefix("id: ")).unwrap();
    assert!(!first(id).starts_with("event: start"), "this one is right");
    assert!(first(&id.replace("-0", "-999")).starts_with("event: start"));
}

#[test]
fn a_step_can_put_another_answer_in_the_place_of_a_stream() {
    async fn closes(_: (), _: &Request, next: Next<()>) -> Response {
        let _ = next.run(()).await;
        Refusal::new(503, "Closed for the night").into()
    }
    let topic = Topic::<Note>::new();
    let feed = topic.clone();
    let service = Service::new().on(new_notes::serve_in(&Layer::new().step(closes), move |()| {
        let feed = feed.feed();
        async { Ok(feed) }
    }));
    let reply = wait_for(service.reply(new_notes().into()));
    assert_eq!((reply.response.status, reply.stream.is_none()), (503, true));
}

#[test]
fn a_busy_server_is_asked_later() {
    let topic = Topic::new();
    let service = streaming(&topic).max_streams(1, 2);
    let open = |user: &str| {
        let request = Request::from(new_notes()).header("Authorization", &format!("Bearer {user}"));
        wait_for(service.reply(request))
    };
    let first = open("ada");
    assert!(first.stream.is_some());
    assert_eq!(open("ada").response.status, 429);
    let second = open("bob");
    assert_eq!(open("eve").response.status, 503);
    let app = listening();
    app.answer_from(&service);
    assert_eq!(app.texts()[1], "false None");
    drop((first, second));
    app.advance(1_000);
    app.answer_from(&service);
    assert_eq!(app.texts()[1], "true None");
}

#[test]
fn a_stream_wakes_who_waits_and_closes_with_its_screen() {
    let topic = Topic::new();
    let service = streaming(&topic);
    let mut stream = wait_for(service.reply(new_notes().into())).stream.unwrap();
    wait_for(stream.next());
    let sender = topic.clone();
    let sending = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        sender.send(note(1, "from another thread"));
    });
    let part = wait_for(stream.next()).unwrap();
    assert!(String::from_utf8(part).unwrap().contains("from another thread"));
    sending.join().unwrap();

    let app = Headless::mount(|| {
        let shown = signal(true);
        ux! {
            View {
                if shown {
                    {
                        stream_endpoint(new_notes, |_| {});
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
    assert_eq!(ask_in(&service, new_notes()).0, 500, "`answer` cannot give a stream");
}
