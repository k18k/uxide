---
name: uxide
description: Build iOS, Android, web, macOS and Linux apps in Rust with the Uxide framework. Use when a project depends on the `uxide` crate or has a `uxide.toml`, or when asked to write, change, test or run a Uxide app, a `ux!` block or a `#[component]` of Uxide.
---

# Building apps with Uxide

Uxide is a Rust framework with native views: UIKit on iOS, Android views on Android, the DOM on the web. It is not React, Leptos or Dioxus: when their API and this page differ, this page is right.

## The one thing to understand

A component function runs **once**. It builds the views and never runs again. What changes later are single properties that read a signal.

```rust
use uxide::headless::Headless;
use uxide::prelude::*;

#[component]
fn Counter() -> impl IntoView {
    let count = signal(0);

    ux! {
        View {
            padding: 24,
            gap: 16,
            Text { font_size: 28, bold: true, "Count: {count}" }
            Button {
                disabled: move || count.get() >= 3,
                on_click: move || count.update(|n| *n += 1),
                "Add one"
            }
        }
    }
}

let app = Headless::mount(Counter);
app.click("Add one");
assert_eq!(app.texts(), ["Count: 1"]);
```

So:

- `let double = count.get() * 2;` in the body is computed once and never updates. Use `memo(move || count.get() * 2)` or read the signal in a closure.
- `"Count: {count}"` updates by itself: name the signal in the text.
- `name: move || value` makes a property reactive, and so do a closure in a variable and a signal: `text: title`. `name: value` sets it once.
- `ux!` may hold several elements side by side at the top.
- Each branch and handler is its own closure. A value that is not `Copy` and is used in two of them goes into `stored(value)`: `.with(|v| …)`, `.get()`.
- These accept a closure: `text`, `color`, `background`, `border_color`, `opacity`, `offset_x`, `offset_y`, `scale`, `rotate`, `disabled`, `label`, `selected`, a list's `count`, a tab's `badge` and the `title` of a `Stack`. The others, such as `padding` or `font_size`, are fixed; use an `if` to change them.

## Project

```text
my-app/
  Cargo.toml
  uxide.toml        name, id, version, icon, fonts, platform settings
  src/lib.rs        the app; #[uxide::main(ios, android, web)] starts it and says what it is for
  assets/icon.png
```

`uxide new my-app --template tabs` (or `sign-in`, `server`) starts with several screens and tests. `uxide upgrade` takes the newest version of Uxide.

The Xcode, Gradle and web projects are generated in `target/uxide/` on every run. Never edit them; change `uxide.toml`.

| Command | What it does |
|---|---|
| `cargo test` | Runs the tests. No device needed. Do this first. |
| `uxide build web` | Release build. Also `ios` and `android`; signed for the stores with `ios --archive` and `android --bundle`. `uxide submit` uploads them: only when asked to. |
| `uxide run web --watch` | Runs and rebuilds after each change. **Does not end by itself**, so start it in the background. |
| `uxide run mac`, `uxide build mac` | An app for macOS, only on a Mac with Xcode: `--watch`, `--hot`; `build` makes a `.dmg`, `--archive` one for the App Store. `mac` is a target of its own beside `ios`; its Swift comes from `ios/` and `mac/`. See the [guide](https://docs.uxide.dev/guide/mac.html) |
| `uxide run gtk`, `uxide build gtk` | An app for Linux with GTK 4, only on Linux; needs `libgtk-4-dev libsoup-3.0-dev`, and Clang to ship it. `build` makes `.deb`, `.rpm` and a package for pacman, with `--arch x86_64,aarch64,armv7` or `all`. See the [guide](https://docs.uxide.dev/guide/gtk.html) |
| `uxide run windows`, `uxide build windows` | An app with WinUI 3, only on Windows 11: `--watch`, `--hot`. `build` makes a folder with the `.exe` and a `.zip`, and with `--msi` an installer too. See the [guide](https://docs.uxide.dev/guide/windows.html) |
| `uxide doctor` | Says what is missing for the platforms of the app |
| `uxide clean` | Deletes old builds when the disk is full; `--all` everything that can be built again. Better than `cargo clean`, which also deletes the names for crash reports |
| `uxide run … --env NAME=value` | `env("NAME")` returns it in the running app, `None` in a released one |
| `uxide run ios --hot`, also `android`, `web`, `mac`, `gtk`, `windows` | Loads changes into the running app and keeps its state and the open screens |
| `uxide run --preview` | Prints a QR code that opens the app in Uxide Preview on a phone, and reloads it after changes. It keeps running and serves the network, so start it only when asked. Native code of the project is left out. `uxide preview install ios` or `android` puts Uxide Preview on the phone |
| `uxide run android --watch` | Runs on an emulator or a connected device; `--device <serial>` chooses one |

## Elements

| Element | Properties |
|---|---|
| `View` (column), `Row`, `ScrollView`, `Layers` (children on top of each other, the first at the bottom) | `padding`, `padding_x`, `padding_y`, `padding_top`, `padding_bottom`, `padding_start`, `padding_end`, `gap`, `align`, `justify`, `background`, `corner_radius` (also `_top`, `_bottom`), `shadow`, `border` (also `_top`, `_bottom`, `_start`, `_end`), `border_color`, `on_click`, `on_long_press`, `on_drag: move \|drag: Drag\| …`, `on_pinch: move \|pinch: Pinch\| …` |
| `Text` | `font_size`, `bold`, `weight`, `line_height`, `font`, `color`, `align`, `max_lines`, `selectable`, `text`, `spans: ["a ".into(), Span::new("b").bold().color(Color::Danger)]`. A part is a link with `Span::new("@ada").on_click(\|\| …)` or `Span::link("the guide", "https://…")` |
| `Button` | `on_click`, `disabled`, `text` |
| `IconButton` | `icon: icons::PLUS`, `label`, `on_click`, `disabled`, `size`, `color` |
| `Split` | Two children with a line to drag between them, for wide windows: `size` (a `Signal<f64>`), `min`, `max`, `vertical` |
| `TextInput` | `value` (a `Signal<String>`), `placeholder`, `secure`, `keyboard`, `content`, `multiline` (with `max_lines` before it scrolls), `autofocus`, `plain`, `bare` (no frame or line: put it into a `Row` of your own), `font_size`, `weight`, `on_submit`, `on_focus`, `on_blur`, `return_key: ReturnKey::Next`, `focus: handle` (from `focus_handle()`, with `take()` and `release()`) |
| `Switch` | `value` (a `Signal<bool>`), or for what is saved elsewhere `checked` and `on_change: move \|wanted\| …`: it moves only when `checked` does |
| `Slider` | `value` (a `Signal<f64>`), `min`, `max`, `step`, `on_release: move \|value: f64\| …`, `label` |
| `Select`, `Segments`, `RadioGroup` | `value` (a signal of any `Clone + PartialEq` type), `options: [(value, "Text"), …]` or a closure, `label`; `Select` also `placeholder` |
| `Checkbox` | `value` (a `Signal<bool>`), or `checked` and `on_change`; a string |
| `ProgressBar` | `value` from 0 to 1; without it the end is unknown |
| `Image` | `source` (a web address, or the `url` of a `PickedFile`; a closure in the rows of a `List`), `placeholder`, `corner_radius`, `alt`, `on_load`, `on_error`; set `width` and `height` |
| `Icon` | `path` (`icons::HOME` or SVG path data for a 24×24 grid), `size`, `stroke`, `color` |
| `Canvas` | Charts and drawings: `shapes: move \|size: Size\| vec![Shape::line(points, 2, Color::Accent), Shape::bar(x, y, width, height), Shape::text("Jan", x, y).font("…"), …]`; `shape.bounds()` is the rectangle around a shape or a text, also `area`, `dot`, `path`; `on_hold: move \|place: Option<Point>\| …`. Give it a `label` and a `height` |
| `List` | `count`, `row`, `on_select`, `columns: 2` with `gap: 12` (items side by side; closures work), `row_padding: 0` and `separators: false` or `Separators::Inset(68)`, `on_swipe: ("Delete", move \|index\| …)`, `on_move: move \|from, to\| …` (dragged to another place: move the item in the data); `on_refresh` with `refreshing: move \|\| query.fetching()`, `stick_to_end: true` for a chat, `scroll: handle` (from `scroll_handle()`, with `to_end()`, `to_row(index)`); all three also on `ScrollView` |
| `Tabs` with `Tab` | `selected` (a `Signal<usize>`) on `Tabs`; `title`, `icon`, `badge` on each `Tab` |
| `Stack` | `title` (can follow signals), `action: (icons::PLUS, "New", move \|\| …)`, `hide_header`. In a pushed screen call `set_title(move \|\| …)` and `header_action(icon, "Label", handler)`, with `.leading()` and `.destructive()` if wanted. Works in a sheet too |
| `Spinner` | |

Everything from `View` to `List`, and `Spinner`, also takes `grow`, `width`, `height`, `min_width`, `max_width`, `opacity`, `offset_x`, `offset_y`, `scale`, `rotate`, `flip` (degrees, like a card), `spin` and `pulse` (milliseconds of one round, without an end; never use a timer for it; movements of your own go into `on_frame(move |time| …)`), `animate` (milliseconds for a change of these or of `background`) `appear` and `disappear` (`Appear::{Fade, Rise, Grow}`), and for screen readers `label` and `selected`. Give a `label` to buttons that are only an icon and to text fields; the compiler warns about a button without a name. Texts grow with the size set in the system, so do not give a `height` to containers with text. `menu: [MenuItem::new("Rename", move || …), …]` on a `Button` or any element opens a menu of the system on a tap, `context_menu` on a long press or a right click; items take `.checked(…)`, `.disabled(…)`, `.destructive()`. `animate_layout: 250` on a container lets its children glide when a `for` with keys or an `if` in it changes. `Row { wrap: true, … }` puts children that do not fit into another line. In a `Row`, a child is as wide as its content; `grow: 1` stretches it. Sizes are in points.

Enums: `Align::{Start, Center, End, Stretch}`, `Justify::{Start, Center, End, SpaceBetween}`, `Weight::{Regular, Medium, Semibold, Bold}`, `Keyboard::{Text, Number, Decimal, Email, Phone, Url}`, `ContentType::{Name, Email, Password, NewPassword, OneTimeCode}`.

To put something in a corner, use `Layers` with a `View { align: Align::End, justify: Justify::End, … }`. There are no margins and no absolute positions. Do not invent properties: if one is not listed here, check `cargo doc -p uxide --no-deps`.

## Components

Parameters become properties, all of them required. Values are converted with `Into`, so `"text"` works for a `String`; for a `u32` or `usize` property write the number with its type, `7u32`. A handler is a property of the type `Handler`: `on_done: Handler`, then `on_done.run()`. Nested elements arrive as `children`.

```rust
use uxide::prelude::*;

#[component]
fn Card(title: String, children: Children) -> impl IntoView {
    ux! {
        View {
            padding: 16,
            gap: 8,
            background: Color::Surface,
            corner_radius: 12,
            Text { bold: true, "{title}" }
            {children}
        }
    }
}

// A component gets plain values. To let it follow a change, pass the signal.
#[component]
fn Total(count: Signal<i32>) -> impl IntoView {
    ux! { Text { "Total: {count}" } }
}

#[component]
fn Screen() -> impl IntoView {
    let count = signal(2);
    ux! {
        Card {
            title: "Basket",
            Total { count: count }
        }
    }
}

let app = uxide::headless::Headless::mount(Screen);
assert_eq!(app.texts(), ["Basket", "Total: 2"]);
```

A component for some targets has them in its attribute, and `else` says what is there on the others. Without `else` the compiler refuses it in an app that is for one of them. Inside of it only its own targets count, so a module for phones needs no fallback there:

```rust
use uxide::prelude::*;

#[component(ios, android)] // or #[component(not(web))]
fn Shake() -> impl IntoView {
    ux! { Text { "Shake to undo" } }
}

#[component]
fn Help() -> impl IntoView {
    ux! { Shake {} else { Text { "Press Ctrl+Z" } } }
}
```

## Conditions and lists

`if`, `if let`, `match` and `for` work inside `ux!`. They read signals and replace only their own children.

```rust
use uxide::prelude::*;

#[component]
fn Names() -> impl IntoView {
    let names = signal(vec!["Ada".to_string(), "Grace".to_string()]);
    let draft = signal(String::new());

    ux! {
        View {
            TextInput { value: draft, placeholder: "Name" }
            Button {
                on_click: move || {
                    names.update(|names| names.push(draft.get()));
                    draft.set(String::new());
                },
                "Add"
            }
            if names.with(Vec::is_empty) {
                Text { "Nobody yet" }
            } else {
                Text { "People" }
            }
            for name in names.get() {
                Text { "{name}" }
            }
        }
    }
}

let app = uxide::headless::Headless::mount(Names);
app.type_text("Name", "Linus");
app.click("Add");
assert_eq!(app.texts(), ["People", "Ada", "Grace", "Linus"]);
```

- These blocks can run many times, so `clone()` what a `for` or a nested component would otherwise move out.
- A value matched with `match` or `if let` needs `Clone` and `PartialEq`.
- `for` creates all its rows again on every change. When rows hold state or text fields, start the body with a key, `for (id, name) in people.get() { key: id, Person { name } }`: rows of unchanged items then stay. The items need `Clone` and `PartialEq`. For anything long use `List`, which reuses rows. A row is built once around a signal with the index it shows, so read that index in closures. `List` scrolls by itself: do not put it in a `ScrollView`. A row whose item has changed is built again too, so a row that edits its own item loses the cursor: loop over the ids only, `for id in people.with(ids) { key: id, Person { id } }`, and let the row read its item.

```rust
use uxide::prelude::*;

#[component]
fn Numbers() -> impl IntoView {
    let numbers = signal((0..10_000).collect::<Vec<i32>>());
    let label = move |index: usize| numbers.with(|all| all.get(index).map(|n| format!("Row {n}")).unwrap_or_default());

    ux! {
        List {
            count: move || numbers.with(Vec::len),
            row: move |index: Signal<usize>| ux! { Text { text: move || label(index.get()) } },
            on_select: move |index: usize| alert("Selected", &label(index)),
        }
    }
}

let app = uxide::headless::Headless::mount(Numbers);
assert_eq!(app.list_counts(), [10_000]);
```

## State

| | |
|---|---|
| `signal(value)` | State. `Copy`, so closures capture it without cloning. `get`, `set`, `update`, `with`, `get_untracked` |
| `memo(move \|\| …)` | A value computed from signals |
| `effect(move \|\| …)` | Runs now and whenever a signal it read changes. For side effects such as saving, not for computing values |
| `batch(\|\| …)` | Several changes, one update |
| `provide_context(value)`, `use_context::<T>()` | Share a value with everything below a component. Put signals in it |

State belongs to the screen that created it and goes away with it.

## Screens

`Tabs` or `Stack` is the root of the app. Then, from handlers:

- `push("Title", move || ux! { Details { id: id } })`, `pop()`, `pop_to_root()`, `replace("Title", Home)`; `on_return(move || orders.refetch())` runs when the user comes back to this screen
- `sheet(Settings)`, `dismiss()`; `let s = Sheet::open(Settings)` for `s.dismiss()`, `s.on_dismiss(|by| …)`, `s.modal(true)`
- `alert("Title", "Message")`, `confirm("Delete?", "This cannot be undone.", move || …)`; with your own buttons `Dialog::new("Delete?").action("Delete").cancel("Keep").destructive().ask(move || …)`

Addresses, for links and for the browser's address bar and back button:

```rust
use uxide::prelude::*;

#[derive(Route)]
enum Page {
    #[route("/")]
    Home,
    #[route("/orders/{id}?tab={tab}")]
    Order { id: u32, tab: Option<String> },
}

#[component]
fn App() -> impl IntoView {
    routes(
        || Page::Home, // reactive: the address while no screen is pushed
        |page| match page {
            Page::Home => {}
            Page::Order { id, .. } => push("Order", move || ux! { Text { "Order {id}" } }),
        },
    );
    ux! { Stack { title: "Home", Button { on_click: || go(Page::Order { id: 7, tab: None }), "Open" } } }
}

let app = uxide::headless::Headless::mount(App);
app.click("Open");
assert_eq!(app.address(), "/orders/7");
assert!(app.open_link("myapp://orders/8"));
```

Call `routes` once, in the root component. With tabs, its first closure reads the `selected` signal and the second sets it. Links on phones need `scheme` or `domains` under `[app]` in `uxide.toml`.

## Phones and computers

`Tabs` is a bar at the bottom of a phone and a sidebar on a wide window, by itself. For other differences use `wide()`, which is reactive: false on phones, true on tablets and computers.

```rust
use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    let page = signal(0_usize); // above the `if`: survives a change of layout
    ux! {
        if wide() {
            Row {
                View { width: 260, Button { on_click: move || page.set(1), "Saved" } }
                match page.get() {
                    0 => { Stack { title: "Inbox", Text { "Inbox" } } }
                    _ => { Stack { title: "Saved", Text { "Saved" } } }
                }
            }
        } else {
            Tabs {
                selected: page,
                Tab { title: "Inbox", icon: icons::MAIL, Text { "Inbox" } }
                Tab { title: "Saved", icon: icons::HEART, Text { "Saved" } }
            }
        }
    }
}

let app = uxide::headless::Headless::mount(App); // the size of a phone
app.resize(1280, 800);
app.click("Saved");
assert_eq!(app.texts(), ["Saved"]);
```

Changing the layout rebuilds what is inside the `if`, so create shared state above it. `window_size()` gives exact points.

## Forms

A form comes from a struct, also for one field. Do not write signals, checks and error texts by hand. `cargo add uxv`:

```rust
use uxide::prelude::*;
use uxv::Uxv;

#[derive(Uxv)]
struct SignUp {
    #[uxv(email, label = "E-mail")]
    email: String,
    #[uxv(password, min = 8)]
    password: String,
    #[uxv(rule = accepted, label = "I agree to the terms")]
    terms: bool,
}

fn accepted(terms: &bool) -> bool {
    *terms
}

#[component]
fn Join() -> impl IntoView {
    let form = form::<SignUp>();
    ux! { Form { form: form, on_submit: |data: SignUp| alert("Welcome", &data.email), "Join" } }
}
# let app = uxide::headless::Headless::mount(Join);
# app.click("Join");
```

- It shows every field, with its keyboard, and its mistakes at the right moment. Never disable the button for a mistake; `disabled: move || join.pending()` is for the time while it sends.
- A layout of your own: put `Field { of: SignUp::EMAIL }` inside, in a `Row` or an `if`. An element inside a `Field` takes the place of the usual one, with `form.get(…)` and `form.set(…)`. Maps and enums with data need that.
- A struct inside shows its fields, and a `Vec` a list with buttons. By hand: `Field { of: Order::ADDRESS.then(Address::CITY) }`, and `for line in form.items(Order::LINES) { key: line, Field { of: line.then(Line::COUNT) } Button { on_click: move || line.remove(), "Remove" } }` with `form.add(Order::LINES)`.
- With a procedure of the server write `on_submit: api::orders::place, on_done: |order| …`. The button waits by itself, and what the server refuses stands at its field: no `mutation`, no `disabled`, no `refuse`.
- Steps: `if form.check(SignUp::EMAIL) { step.set(2) }`. Data that comes later: `form.fill(data)`. From any other server: `form.fail(SignUp::EMAIL, "Is taken")`, `form.fail_all(…)`, `form.refuse(&errors)`.
- Rules: `min`, `max`, `email`, `url`, `date`, `same_as = password`, `rule = a_function`. An empty text is fine unless the field says `min = 1`. Other languages: `set_form_words`. [More](https://docs.uxide.dev/guide/forms.html).

## Data from a server

Use `query` to read and `mutation` to write. For a form with several steps use `mutation_async(async |input: T| { …?; Ok(()) })`: both have `run`, `run_then`, `pending()` and `error()`, so never keep those by hand. For a server of your own see the next part. Requests and timers can be awaited without `tokio` or `reqwest` (see Async code). Data takes `#[derive(Uxv)]` of the crate `uxv`, never serde; it is not in the prelude.

```rust
use uxv::Uxv;
use uxide::headless::Headless;
use uxide::prelude::*;

#[derive(Clone, PartialEq, Uxv)]
struct Todo {
    title: String,
}

#[derive(Uxv)]
struct NewTodo {
    title: String,
}

#[component]
fn Todos() -> impl IntoView {
    let todos = query::<Vec<Todo>>("todos", || Request::get("https://example.com/todos"));
    let add = mutation(|title: &String| {
        Request::post("https://example.com/todos").json(&NewTodo { title: title.clone() })
    });

    ux! {
        View {
            match todos.get() {
                Load::Loading => { Spinner {} }
                Load::Failed(error) => { Text { color: Color::Danger, "{error}" } }
                Load::Ready(todos) => {
                    for todo in todos.clone() {
                        Text { text: todo.title }
                    }
                }
            }
            Button {
                disabled: move || add.pending(),
                on_click: move || add.run_then("Milk".to_string(), |_: Todo| invalidate("todos")),
                "Add milk"
            }
        }
    }
}

let app = Headless::mount(Todos);
app.respond("https://example.com/todos", Ok((200, r#"[{"title": "Bread"}]"#)));
assert_eq!(app.texts(), ["Bread"]);
```

- `query_async(|| key, QueryOptions::new(), async || { … Ok(value) })` caches the result of several requests.
- Queries with the same key share one request and one cached answer. Include what the request depends on in the key: `format!("todo/{id}")`.
- `query_options` adds `stale_time`, `refetch_every` and `retries`.
- `let chat = socket("wss://…", move |message: Message| …)` keeps a WebSocket open while the screen is shown and connects again by itself; `chat.send(&message)` returns `false` while `chat.is_open()` is; `socket_text` and `socket_bytes` for other formats. For large files: `Request::get(url).download("film.mp4", |progress| …, |file| …)` and `Request::put(url).upload(&file, |progress| …, |answer| …)`.
- `http::set_base_url` applies to every request with a path like `/posts`, and `http::set_header` to every request to that server.

## A server in Rust (RPC)

Uxide has an RPC server built in, in the shape of tRPC. When the app has a server of its own, use it: no other web framework, and no requests written by hand. A **procedure** is one `async fn` with its body, its name is its address, and the app calls it. The first argument is the **context**, whose type says who may call:

```rust
use uxide::headless::Headless;
use uxide::prelude::*;
use uxide::rpc::{self, mutation, query, subscription}; // not the `query` of the prelude

mod api { // src/api.rs, with a file for each module
    use uxide::rpc;

    pub mod posts { // src/api/posts.rs
        use uxv::Uxv;
        use uxide::rpc;

        #[rpc::server] // what only the server needs: also at a function or a whole module
        use super::context::{App, Session};

        #[derive(Debug, Clone, PartialEq, Uxv)]
        pub struct Post { pub id: u32, pub title: String }
        #[derive(Uxv, rpc::Error)] // must not implement `std::error::Error`
        pub enum AddError { TitleTaken }

        #[rpc::query]
        pub async fn list(app: App) -> rpc::Result<Vec<Post>> {
            Ok(app.posts.lock().unwrap().clone())
        }
        #[rpc::mutation]
        pub async fn add(session: Session, title: String) -> rpc::Result<Post, AddError> {
            let mut posts = session.app.posts.lock().unwrap();
            if posts.iter().any(|post| post.title == title) {
                return Err(AddError::TitleTaken.into());
            }
            let post = Post { id: session.user, title };
            posts.push(post.clone());
            session.app.news.send(post.clone());
            Ok(post)
        }
        #[rpc::subscription] // one message after the other
        pub async fn added(app: App) -> rpc::Result<rpc::Feed<Post>> {
            Ok(app.news.feed())
        }
    }

    #[rpc::server]
    pub mod context { // src/api/context.rs
        use std::sync::{Arc, Mutex};
        use uxide::rpc;
        use super::posts::Post;

        #[rpc::root] // every request begins with it
        #[derive(Clone, Default)]
        pub struct App { pub posts: Arc<Mutex<Vec<Post>>>, pub news: rpc::Topic<Post> }
        pub struct Session { pub app: App, pub user: u32 }

        #[rpc::middleware] // a procedure that takes a `Session` passes here by itself
        async fn session(app: App, request: &rpc::Request) -> rpc::Result<Session> {
            match request.bearer() {
                Some("token") => Ok(Session { app, user: 7 }), // look it up in your database
                _ => Err(rpc::Refusal::new(401, "Sign in first").into()),
            }
        }
    }

    rpc::router! { // every procedure there is; the names are those of the modules
        posts: { list, add, added },
    }
}
use api::posts::AddError;

// `src/main.rs` is the program for your server, and `uxide run` starts it with the app:
//     fn main() -> std::io::Result<()> {
//         uxide::server::run_blocking(api::router(App::default()), "127.0.0.1:8080")
//     }

// The app.
#[component]
fn Posts() -> impl IntoView {
    let all = query(api::posts::list); // with arguments: query(move || api::posts::list(page.get()))
    let add = mutation(api::posts::add);
    subscription(api::posts::added, |_| invalidate(api::posts::list)).on_start(|| invalidate(api::posts::list));
    ux! {
        View {
            if let Load::Ready(all) = all.get() { for post in all { Text { text: post.title } } }
            Button {
                disabled: add.is_running(),
                on_click: move || add.run("First".into()).then(|result| match result {
                    Ok(_) => {}
                    Err(rpc::Failed::Refused(AddError::TitleTaken)) => alert("Not added", "This title is taken"),
                    Err(other) => alert("Not added", &other),
                }),
                "Add"
            }
        }
    }
}

let app = Headless::mount(Posts);
app.click("Add");
app.answer_from(&api::router(Default::default())); // both together, without a network
assert_eq!(app.dialogs(), ["Not added: Sign in first"]);
```

- `run_blocking` needs `features = ["server"]` for `uxide`. `uxide new my-app --template server` has all of this in place.
- An app contains only the calls: the target cuts the bodies out. If a build for a phone or the web does not find a name of the server, put `#[rpc::server]` before that import or function.
- `run` takes several arguments as a tuple, `run((id, done))`, and none as `run(())`. In async code: `api::posts::add(title).await`.
- `uxide run <platform>` starts this server with the app; put its address into `[run.env]` and read it with `env("API_URL")`. HTTPS is the work of what stands before it.
- `?` turns any error into a plain 500 for the app, and the reason goes to the log. `rpc::Refusal::new(404, "…")` is for what the user should read. Functions that several procedures call return `Result<T, rpc::Refusal>`.
- Never put a check into single procedures: write a middleware that makes another type of context, and take that.
- Types of a procedure take `#[derive(Uxv)]`, not serde. Their rules, such as `#[uxv(min = 1)]`, run on the server by themselves before the body: do not check them again there. The app gets `Failed::Invalid(errors)`. `#[uxv(in = Order)]` and `fn rule(value: &u32, order: &Order, place: &uxv::Place) -> bool` for a rule that reads the whole. A rule that needs the database: `#[uxv(server = is_in_stock(product))]` and `#[rpc::server] async fn is_in_stock(count: &u32, product: &u32, app: &App) -> Result<(), String>`, the context last. Never check such things by hand in the body, except in a transaction.
- `#[uxv(rename = …)]`, `rename_all` and `rename_all_fields` (the fields in the variants of an enum) are only for JSON that somebody else has designed. Leave them out between your app and your server: both use the same struct.
- Every call is a `POST /rpc/posts.add` with JSON. Do not add methods or addresses.
- For released apps: a new argument has to be an `Option`, and a field that an answer has must stay. For anything else add a new procedure.
- The [guide](https://docs.uxide.dev/guide/server.html) has the limits, a middleware that sees the answer, and how it fits into axum, and [another page](https://docs.uxide.dev/guide/sessions.html) signing in and out.

## Async code

Handlers in `ux!` can be async (while one waits, another tap on the same element does nothing, so no `busy` signal is needed against double taps; for every tap `on_click: move || spawn(…)`); elsewhere use `spawn(async move { … })`. Await `Request` (or `.fetch::<T>()` for JSON), `Dialog` (gives `bool`), `sleep(500)`, native calls such as `Secrets::get("token").or(|| None)`, `background(move || work())` for long computations, `background_job(work, input).on_report(…)` for those with progress or in a browser (`fn work(job: &Job<P>, input: I) -> O`, types with `Uxv`, gives `None` if stopped), and `answer(|done| pick_photo(done))` for anything with a callback.

```rust
use uxide::prelude::*;

#[component]
fn Remove(id: u32) -> impl IntoView {
    let error = signal(String::new());
    ux! {
        View {
            Button {
                on_click: async move || {
                    if Dialog::new("Remove it?").action("Remove").await
                        && let Err(message) = Request::delete(format!("https://example.com/{id}")).await
                    {
                        error.set(message);
                    }
                },
                "Remove"
            }
            Text { "{error}" }
        }
    }
}
```

In tests, `answer_dialog`, `respond` and `advance` let the code go on. Other threads change signals through `let ui = main_thread(); ui.run(move || …)`. If an SDK needs tokio, implement `uxide::Runtime` for it and call `uxide::set_runtime` before `launch`.

## Device and storage

`storage::{get, set, remove, get_json, set_json}`, `copy_to_clipboard`, `share`, `open_url`, `haptic`, `keep_screen_on(true)` and `lock_orientation(Orientation::Landscape)` (for as long as the component that calls them is shown), `ask_for_review()` (iOS; `false` elsewhere), `locale`, `language()` (one of `languages` in `uxide.toml`), `format::{number, decimal, percent, currency, compact, date, date_as, time, ago}` (written for the user's region: use these, not `format!`, for amounts and dates), `#[endpoint(GET, "/todos/{id}")] pub fn todo(id: u32) -> Todo;` with `query_endpoint(move || todo(id))` and `Service` (see [A server in Rust](#a-server-in-rust)), `t!("cart.items", count: n)` (texts from `texts/<language>.toml`, plural forms as `items.one`, `items.other`; checked by the compiler), `after(ms, …)`, `every(ms, …)`.

- `storage` is not encrypted. Tokens go into `Secrets::set(key, value).run()`, `Secrets::get(key).then(|token| …)`, on every platform.
- `data_dir()` and `cache_dir()` give crates that keep files a folder; `None` on the web.
- For a PDF (invoice, receipt, report, ticket) use the crate `uxpdf`: a function with `#[pdf]` and `uxpdf! { … }`, in a file of its own, then `share_file("receipt.pdf", "application/pdf", Receipt(order).bytes()?)`. See the [guide](https://docs.uxide.dev/guide/pdf.html).
- `pick_photo(|file| …)`, `take_photo`, `pick_file` give a `PickedFile`: use `file.url` as an `Image` source, and send it with `Request::post(url).send_form(FormData::new().text("title", "Lunch").file("photo", file), |answer| …)`. iOS needs `NSCameraUsageDescription` for the camera.
- `Notifications::ask()`, then `Notification::new(id, title, text).link("/orders/7").after(3600).show()`; without `after` at once. `Notifications::cancel(id)` removes it. `Notifications::badge(count)` sets the number on the icon of the app, 0 takes it away; also in `#[uxide::wake]`.
- Buttons (iOS, Android): `.reply("answer", "Answer").button("read", "Mark as read")` on a `Notification`. In `#[uxide::wake]`: `Notifications::on_button(async |pressed| …)` with `pressed.id`, `.button`, `.text`, `.link`. Tests: `app.press_notification("7", "answer", "Yes")`.
- Messages from a server: `Notifications::on_token(|token| …)` in the root component sends every token to your server (`token` has `Uxv`: `service`, `token`), `Notifications::register().await` in a tap asks the user and gives `Result<PushToken, String>`, `on_message(|message| true)` hears of one while the app is in front and says whether it is shown, `unregister()` when the user signs out. A tap opens the `link` in the message by itself. It needs `google_services = "google-services.json"` under `[android]`, `push_key` under `[web]`, and a `team` for iOS; see the guide page `push`. Tests: `app.reply_native("Push.register", PushToken::new(PushService::Firebase, "abc"))`, `app.receive_push(&message)`.
- Look at a message before it is shown, also while the app is closed (iOS, Android): `#[uxide::wake] fn wake() { Notifications::on_wake(async |message| Wake::Show(Notification::new(id, title, text).link("/x"))) }`, and call `wake()` first in `main`. Other answers: `Wake::AsSent`, `Wake::Quiet`, `Wake::Ring(Ring::new(id, name).text("Video call").video().own_sound().link("/calls/7"))`, which lets the phone ring (`.ring()` does it from the app); `Ringing::on_event(async |id, event| …)` in `wake` hears `Rings`, `Answered`, `Declined`, and with `own_sound()` (the app uses `CallSound`; on iOS the call then works on a locked phone) `Ended` and `Muted(on)`; `Ringing::stop(id)` ends it, `Ringing::mute(id, on)` tells the system. A call that the user starts: `Ring::new(id, name).call()` before `CallSound::start`, `Ringing::connected(id)` when the other side answers, `Ringing::stop(id)` at the end; iOS shows it on the lock screen. No components and no signals of the app in there. iOS needs `"mutable-content": 1`, and for calls the token of `Ringing::on_token`.
- The sound of a call that the app carries itself: `let sound = CallSound::start("Ada").await?` (`uxide::call_sound`), kept in a signal until the call ends. `CallSound::speaker(true)` for a single button; for a list `CallSound::outputs()`, `CallSound::output()` (both reactive, `Output` has `kind: OutputKind` and `name`) and `CallSound::choose(&output)`.
- `Permission::Microphone.ask(|granted| …)` and the reactive `.access()` (`Granted`, `Denied`, `NotAsked`…), also for `Camera`, `Location`, `Contacts`, `Photos`, `Notifications`; `open_app_settings().run()`, with `.or(|| …)` before `.run()` in an app that is for web, gtk or windows too after a no. iOS needs its text under `[ios.info]`, and in an app with several `languages` also under `[ios.info.pl]`. Tests: `app.deny(Permission::Camera)`. Do not ask before `pick_photo` and `take_photo`, they do it.
- `Biometrics::unlock("Reason", "Use the PIN").then(|ok| …)` for Face ID and fingerprints; `Biometrics::unlock_with_code("Reason")` takes the code of the phone too, so use it for an app without a password of its own, and offer the lock when `Biometrics::has_code()` says yes; `GuardedSecrets::{set, get, has, remove}` for a value that needs them, with `.or(…)` on the web.
- `Video { source: url, controls: true, height: 220 }`; `let film = player(url)` with `play`, `pause`, `toggle`, `seek`, `load`, `position()`, `duration()`, `state()`, `on_end`, `keep_playing(title, artist)` for the lock screen, `on_next`, `on_previous` for its buttons, shown with `Video { player: film }`; `play_sound(asset("ding.mp3"))`; `record_audio().await` then `.stop().await` gives a `PickedFile`; `uxide::scanning::Scanner::scan(hint)` reads QR codes and barcodes (iOS, Android, some browsers), `scan_only(hint, &["ean13"])` only those kinds.
- `Lottie { source: asset("success.json"), height: 160, label: "Paid", on_end: move || … }` plays a Lottie file (JSON or `.lottie`), once unless `repeat: true`; `playing`, `speed` and `progress` (0 to 1) follow signals. Tests: `app.native_event("Lottie", json!({ "ended": true }))`.
- `VideoFrames { feed: feed, grow: 1 }` shows frames that Rust brings (`uxide::video::VideoFeed::show`, I420, any thread), `mirrored`, `whole`; `CameraVideo::start(front, |frame| …).await` gives those of a camera and stops when dropped; `ScreenVideo::start(|frame| …).await` those of the screen (on iOS only of the app), with `.on_end(|| …)` for when the user or the system stops it. iOS and Android
- `sign_in(OAuth::new(authorize_url, client_id).redirect("myapp://signed-in").scopes(["profile"])).await` opens the provider in the system's browser (PKCE and state are done); then `code.exchange(token_url).await` gives `Tokens` to keep in `Secrets`, with `is_fresh()` and `renew(…)`. `sign_in_at(address, redirect)` opens an address that a library has made and gives back the last one. `uxide::sign_in::AppleSignIn` on iOS. Tests: `app.sign_in("myapp://signed-in?code=abc")`.
- `on_screen(|screen| track(screen.name()))` in the root component hears of every screen the user sees, for analytics; `screen.route()` is `/orders/{id}`.
- `load_flags(url)` in the root component, then `flag("name", true)`, `flag_value("size", 20)`, `update_required()` and `open_store()`; `app_info().version`; `on_crash_report(|report| …)` hands over the last crash as `report.json`.
- Patches for released apps, only if the user wants them: the feature `patchable` of `uxide`, `#[component(patchable)]` on what may change, `#[component(native)]` on what a patchable component uses and must stay native. Their properties are values with `Uxv`, `Signal`s of them or `Rc<dyn Fn(…)>`; context and `global_signal` do not cross. `uxide patch keys` once, `[patchable]` with `url` and `keys`, commit `patches.lock` after `uxide build`, then `uxide patch ios android`. Read https://docs.uxide.dev/guide/patches.html first.
- `[values]` in `uxide.toml` holds what the app reads with `app_value!("server")` (checked by the compiler, no secrets); `[variant.staging]` changes `id`, `name`, `icon`, `values` and other keys for `uxide run ios --variant staging`.
- `[splash]` in `uxide.toml` sets the splash screen (`image`, `background`, `dark_background`); `keep_splash_while(move || matches!(data.get(), Load::Loading))` in the first screen keeps it until the data is there.
- `assets = "assets"` in `uxide.toml` ships a folder: `Image { source: asset("images/empty.png") }`, `read_asset("defaults.json", |file| …)`.
- `WebView { source: url, grow: 1, on_load, on_error, on_navigate: |url: &str| true, on_message: |text| … }`, or `html:`; `page: web_page()` for `run`, `post`, `back`, `reload`. `before: "window.settings = …"` runs before the scripts of each page. In tests `app.web_message(text)`, `app.web_navigate(url)`.
- `share_file(name, mime, contents)` and `save_file(name, mime, contents, |saved| …)` hand out a file.
- `pick_date(Date::today(), |date| …)` and `pick_time(Time::now(), |time| …)` open the system's pickers. `Date` and `Time` have no time zone and are written `2026-12-25` and `08:30`.
- `Database::run("notes.db", vec![Sql::new("SELECT id, text FROM notes WHERE id > ?").bind(0)])` runs SQLite statements in one transaction and answers `Result<Vec<Rows>, String>`; `rows.read::<(i64, String)>()` gives tuples, `read::<Note>()` structs whose fields are in the order of the columns, `Sql::insert("notes", &note)` and `insert_or_replace` write one, and `Bytes(data)` is a value too. `Database::migrate("notes.db", &["CREATE TABLE …", "ALTER TABLE …"]).await` runs the statements this phone has not run yet; only add to the end of the list. The web has none, so add `.or(…)`.
- `Database::encrypted("records.db")` has the same `run(steps)` and `migrate(changes)` on a file that SQLCipher encrypts, with a key the app never sees; `encrypt_from("notes.db")` before the first call moves a plain database into it. It is in no backup. When `is_lost()` answers `Ok(true)` the key is gone: ask the user, then `delete()`. The app must show the license of SQLCipher. Tests: `app.reply_native("EncryptedDatabase.run", …)`.
- A real keyboard: `shortcut("Ctrl+S", "Save", || …)` (Ctrl is ⌘ on Apple devices; `shortcut_label("Ctrl+S")` writes it for the user) and `on_key(move |key| match key { Key::Char('a') => …, Key::Enter => …, _ => {} })` in a component, for as long as it is there. Return `true` for a key you have used. Tests: `app.press_key("Ctrl+S")`.
- `reduced_motion()` is reactive: whether people want less motion. `animate` and `appear` follow it by themselves; with `on_frame` or `next_frame` go to the end at once. Tests: `app.set_reduced_motion(true)`.
- `app_active()` is reactive: false in the background or behind something. `app_state()` tells `Covered` (Control Center, Face ID) from `Background`.
- `cover(locked, || ux! { … })` in the root component shows a lock over everything and keeps what is under it.
- `timestamp()` is the time of day in milliseconds since 1970, on the web too; `app.set_time(ms)` in tests.
- `Request::get(url).send(|answer| …)` gives `status`, `body` and `header("Retry-After")`; `app.respond_with(url, Response::new(429).with_header(…))` in tests. `.start(|answer| …)` returns a `Sending` with `cancel()`.
- `std::thread`, `std::fs` and `std::time::Instant` do not work on the web: use `background`, `storage` and `now()`. On phones, use `std::fs` only under `data_dir()` or `cache_dir()`. For time use `after` and `every`.

## Looks

Set colors once with `set_theme`, each with a light and a dark value, and name them by role. Avoid `Color::hex` in elements: it does not follow dark mode. `Color::Accent.alpha(0.15)` is see-through, `Color::Clear` is nothing. `background: Gradient::vertical([Color::Accent, Color::Clear])` works too, with `horizontal`, `diagonal`, `rising` and `radial`, also as the fill of a `Shape`.

```rust
use uxide::prelude::*;

set_theme(
    Theme::new()
        .color(Color::Accent, 0xC2410C, 0xFB923C)
        .color(Color::Surface, 0xF5F5F4, 0x1C1917)
        .custom("brand", 0x0F766E, 0x5EEAD4),
);
set_theme_mode(Mode::System);

let title = ux! { Text { color: Color::Custom("brand"), "Hello" } };
```

Roles: `Text`, `SecondaryText`, `Background`, `Surface`, `Accent`, `OnAccent`, `Warning`, `Danger`, `Success`, `Separator`.

A designed button is a container with `on_click`: `View { on_click: …, background: Color::Accent, … }`.

## Tests

Test every screen with `Headless`; it needs no device. Mount a component, act, compare.

| Act | Look |
|---|---|
| `click("Text")` for a `Button`, or whatever else has the text | `texts()`, `buttons()`, `is_disabled("Label")` |
| `tap("Text inside")` for a container with `on_click` only | `pushed_titles()`, `sheets()`, `tabs()` |
| `type_text("Placeholder", "…")`, `submit("Placeholder")` | `dialogs()`, `stored("key")` |
| `toggle(0)`, `select_row(3)`, `select_tab("Title")`, `back()`, `swipe_away_sheet()` | `pending_requests()`, `sent_requests()` |
| `respond(url, Ok((200, json)))` or `Err("offline")` | `errors()`: panics in handlers |
| `answer_dialog(true)`, `advance(1_000)` for timers | |
| `long_press("Text")`, `drag("Text", 40.0, 0.0)`, `pinch("Text", 2.0)`, `swipe_row(1)`, `move_row(0, 2)`, `pull_to_refresh()` | `is_refreshing()`, `unnamed_controls()`, `focused()`, `scrolled_to()`, `title()`, `header_actions()` |

`uxide::inspect::signals()` lists the named signals with their values, `elements()` what is shown with its file, line and signals, and `changes()` what has changed why. `uxide run web --inspect` shows them for the running app; its page gets them as JSON from `http://localhost:9100/state`.

`click`, `tap`, `type_text` and `respond` return `false` when they find nothing, so wrap them in `assert!`.

To run a test on real views too, write it for a `Driver`. `cargo test` runs it without a device, `uxide test web` (or `ios`, `android`, `mac`, `all`) with real touches:

```rust
use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    let count = signal(0);
    ux! { Button { on_click: move || count.update(|n| *n += 1), "Clicked {count} times" } }
}

#[uxide::main(ios, android, web)]
fn main() { uxide::launch(App); }

#[uxide::tests] // one such module per app, in place of #[cfg(test)]
mod tests {
    use uxide::testing::Driver;

    async fn a_tap_counts(app: Driver) {
        app.tap("Clicked 0 times").await;       // also long_press, type_into(field, text), submit, back, answer_call, end_call, mute_call
        app.see("Clicked 1 times").await;       // waits; also see_no, texts, size, screenshot, respond(url, …)
    }
}
```

## Your own native views

For something the device can do and Uxide lacks (Bluetooth, health data), declare a native module:

```rust
use uxide::prelude::*;

// Location, contacts and calls exist: uxide::location, uxide::contacts, uxide::calls.
#[native_module(ios, android)] // the platforms with code: ios/Scanner.swift, android/modules/Scanner.kt, web/*.js
trait Scanner {
    fn scan(reason: String) -> bool;      // or Result<T, String>, or Events<T>
}

fn sign_in(open: Signal<bool>) {
    // The web is not on the list, so the call needs a fallback or it does not compile there.
    Scanner::scan("Sign in").or(|| false).then(move |ok| open.set(ok));
}
# let app = uxide::headless::Headless::mount(|| { sign_in(signal(false)); "" });
# assert_eq!(app.native_calls().len(), 1);
```

`.otherwise(|| ...)` runs something else instead, `Events<T>` uses `.or_nothing().each(|value| ...)`. Fallbacks are needed for every platform in `#[uxide::main(…)]`, whichever one you compile for; a library crate always needs them, or returns `Call<Module, T, List>`. Run `uxide check` to compile for all of them. The Swift, Kotlin and JavaScript side is described at https://docs.uxide.dev/guide/modules.html. In tests, answer with `app.reply_native("Scanner.scan", true)`.

When an element is missing, use `Native` with code for each platform. `.value(signal)` ties a number to it, `.data_with(move || points.get())` sends anything with `Uxv`, `.on_event(|event: MyEvent| …)` gets anything it reports. Start from `StepSlider` in [examples/tour](https://github.com/k18k/uxide/blob/main/examples/tour/src/lib.rs), or from `Rating` in [examples/gallery](https://github.com/k18k/uxide/tree/main/examples/gallery), which is written in Swift, Kotlin and JavaScript.

Before you use an element or a module on a platform for the first time, look it up in [What works where](https://docs.uxide.dev/reference/support.html) ([as Markdown](https://docs.uxide.dev/reference/support.md)). It has every element, module and command for iOS, Android, the web, Linux and macOS, says which gaps will stay and what to use instead, and how well each was tried. Tell the user when something they rely on was never tried there.

## Before you say it works

1. `cargo test` passes.
2. `uxide build web` passes. `cargo test` does not compile the platform backends, and this one needs only Rust. With Chrome installed, `uxide test web` says more.
3. Say which platforms you ran the app on, and which you did not.

More: the [documentation](https://docs.uxide.dev/), with [every key of `uxide.toml`](https://docs.uxide.dev/reference/config.html) and the [Rust API](https://docs.uxide.dev/api/uxide/index.html), [what works where](https://docs.uxide.dev/reference/support.html), [ROADMAP](https://github.com/k18k/uxide/blob/main/ROADMAP.md) for what is missing, [examples](https://github.com/k18k/uxide/tree/main/examples) for complete apps.
