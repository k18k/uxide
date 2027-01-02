# What is different from Dioxus, Leptos and React Native

This page puts the code that people write out of habit from Dioxus, Leptos or React Native next to the code that Uxide needs.

Uxide looks like them and works differently. Coding assistants mix them up too, because they have seen much more code of the others. Where this page says "does not compile", the block was compiled to be sure, and every right form is a tested example. For React on the web there is a page of its own, [Coming from React](react.md).

## The names

| Dioxus | Leptos | React Native | Uxide |
|---|---|---|---|
| `rsx! { }` | `view! { }` | JSX | `ux! { }` |
| `fn App() -> Element` | `fn App() -> impl IntoView` | `function App()` | `fn App() -> impl IntoView` |
| `use_signal(\|\| 0)` | `let (n, set_n) = signal(0)` | `useState(0)` | `let n = signal(0)` |
| `use_memo` | `Memo::new` | `useMemo` | `memo` |
| `use_effect` | `Effect::new` | `useEffect` | `effect` |
| `use_resource` | `Resource::new` | `fetch` in an effect, or a library | `query`, `query_async` |
| `div { }` | `<div>` | `<View>` | `View { }` |
| `onclick: move \|_\| …` | `on:click=move \|_\| …` | `onPress={() => …}` | `on_click: move \|\| …` |
| `class`, `style` | `class`, `style` | `style`, `StyleSheet` | properties: `padding: 16` |
| `Router`, `Link` | `<Router>`, `<A>` | React Navigation, Expo Router | `Stack`, `Tabs`, `push`, `routes` |

## A component runs once

The function of a component builds the views and never runs again. Leptos does the same. In Dioxus and React Native the function runs again after each change, so code in its body is always fresh. In Uxide it is not.

**Wrong.** It compiles, and the button says 2 for ever:

```rust
# use uxide::prelude::*;
#[component]
fn Double() -> impl IntoView {
    let count = signal(1);
    let double = count.get() * 2;
    ux! { Button { on_click: move || count.set(4), "{double}" } }
}
# let app = uxide::headless::Headless::mount(Double);
# app.click("2");
# assert_eq!(app.buttons(), ["2"]);
```

**Right.** `memo` follows the signals it reads:

```rust
use uxide::prelude::*;

#[component]
fn Double() -> impl IntoView {
    let count = signal(1);
    let double = memo(move || count.get() * 2);
    ux! { Button { on_click: move || count.set(4), "{double}" } }
}

let app = uxide::headless::Headless::mount(Double);
app.click("2");
assert_eq!(app.buttons(), ["8"]);
```

An early `return` decides once too.

**Wrong.** It compiles, and "Loading" stays:

```rust
# use uxide::prelude::*;
#[component]
fn Report() -> impl IntoView {
    let loading = signal(true);
    after(500, move || loading.set(false));
    if loading.get() {
        return ux! { Text { "Loading" } };
    }
    ux! { Text { "Done" } }
}
# let app = uxide::headless::Headless::mount(Report);
# app.advance(500);
# assert_eq!(app.texts(), ["Loading"]);
```

**Right.** The `if` is inside `ux!`:

```rust
use uxide::prelude::*;

#[component]
fn Report() -> impl IntoView {
    let loading = signal(true);
    after(500, move || loading.set(false));
    ux! {
        if loading.get() { Text { "Loading" } } else { Text { "Done" } }
    }
}

let app = uxide::headless::Headless::mount(Report);
app.advance(500);
assert_eq!(app.texts(), ["Done"]);
```

## A signal is one handle

There is no pair of a reader and a writer, and a signal is not a function.

**Wrong.** Neither line compiles:

```rust,compile_fail
# use uxide::prelude::*;
# fn example() {
let (count, set_count) = signal(0); // Leptos
# }
```

```rust,compile_fail
# use uxide::prelude::*;
# fn example() {
let mut count = use_signal(|| 0);   // Dioxus
count += 1;
# }
```

**Right:**

```rust
use uxide::prelude::*;

let count = signal(0);            // no `mut`
count.set(5);                     // replace the value
count.update(|n| *n += 1);        // change it in place
assert_eq!(count.get(), 6);       // a copy, not `count()`

let names = signal(vec!["Ada", "Grace"]);
assert_eq!(names.with(Vec::len), 2); // read without a copy
```

A signal is `Copy`: `move` closures take it without `clone()`.

## Texts name signals

A text in quotes works like `format!`: only names stand in its braces, no calls and no fields. A signal in it is named without `.get()`, and the text follows it.

**Wrong.** `invalid format string`:

```rust,compile_fail
# use uxide::prelude::*;
# #[component]
# fn Example() -> impl IntoView {
#     let count = signal(0);
ux! { Text { "{count.get()} items" } }
# }
```

**Wrong.** `{count}` without quotes is a place for a view, and a signal is none:

```rust,compile_fail
# use uxide::prelude::*;
# #[component]
# fn Example() -> impl IntoView {
#     let count = signal(0);
ux! { View { {count} } }
# }
```

**Right:**

```rust
use uxide::prelude::*;

#[derive(Clone)]
struct User { name: String }

#[component]
fn Example() -> impl IntoView {
    let count = signal(3);
    let user = signal(User { name: "Ada".to_string() });
    ux! {
        View {
            Text { "{count} items" }
            Text { text: move || format!("Hello, {}", user.get().name) }
            "A text may stand in a View, unlike in React Native"
        }
    }
}
# let app = uxide::headless::Headless::mount(Example);
# assert_eq!(app.texts()[..2], ["3 items", "Hello, Ada"]);
```

## Elements are not HTML

There are no tags in angle brackets and no HTML elements, on the web either. Names of elements start with a capital letter. [Elements](../reference/elements.md) has them all.

**Wrong.** `` `div` is not an element: their names start with a capital letter, like `Div` ``, and there is no `Div`:

```rust,compile_fail
# use uxide::prelude::*;
# #[component]
# fn Example() -> impl IntoView {
ux! { div { h1 { "Hello" } } }
# }
```

**Right:**

```rust
use uxide::prelude::*;

#[component]
fn Example() -> impl IntoView {
    ux! { View { Text { font_size: 28, bold: true, "Hello" } } }
}
# let app = uxide::headless::Headless::mount(Example);
# assert_eq!(app.texts(), ["Hello"]);
```

## A property follows a signal only in a closure

As in Leptos, and unlike in Dioxus and React Native, a value is read once. A closure without arguments, or the signal itself, keeps the property up to date.

**Wrong.** It compiles, and the button is never disabled:

```rust
# use uxide::prelude::*;
#[component]
fn Limited() -> impl IntoView {
    let count = signal(0);
    ux! {
        Button {
            disabled: count.get() >= 1,
            on_click: move || count.update(|n| *n += 1),
            "Add"
        }
    }
}
# let app = uxide::headless::Headless::mount(Limited);
# assert!(app.click("Add") && app.click("Add"));
```

**Right:**

```rust
use uxide::prelude::*;

#[component]
fn Limited() -> impl IntoView {
    let count = signal(0);
    ux! {
        Button {
            disabled: move || count.get() >= 1,
            on_click: move || count.update(|n| *n += 1),
            "Add"
        }
    }
}

let app = uxide::headless::Headless::mount(Limited);
assert!(app.click("Add"));
assert!(!app.click("Add"));
```

Not every property can follow a signal. `padding: move || …` gives ``no method named `padding_with` found``: put two elements into an `if` instead. The [quick reference](../reference/quick.md) says which properties can.

## Handlers get no event

**Wrong.** The name is `on_click`, and `closure is expected to take 0 arguments`:

```rust,compile_fail
# use uxide::prelude::*;
# #[component]
# fn Example() -> impl IntoView {
#     let count = signal(0);
ux! { Button { on_click: move |_| count.set(1), "Set" } }
# }
```

**Right:**

```rust
use uxide::prelude::*;

#[component]
fn Example() -> impl IntoView {
    let count = signal(0);
    ux! { Button { on_click: move || count.set(1), "Set" } }
}
# let app = uxide::headless::Headless::mount(Example);
# assert!(app.click("Set"));
```

Handlers that have something to say take it as a value: `on_select: move |index: usize| …`, `on_drag: move |drag: Drag| …`.

## Text fields share a signal

There is no `oninput` and no `onChangeText`. A field takes the signal itself, writes what is typed into it, and shows what the code sets.

**Wrong.** `` expected `Signal<String>`, found `String` ``:

```rust,compile_fail
# use uxide::prelude::*;
# #[component]
# fn Example() -> impl IntoView {
#     let name = signal(String::new());
ux! { TextInput { value: name.get(), placeholder: "Name" } }
# }
```

**Right:**

```rust
use uxide::prelude::*;

#[component]
fn Example() -> impl IntoView {
    let name = signal(String::new());
    ux! {
        TextInput { value: name, placeholder: "Name" }
        Text { "Hello, {name}" }
    }
}

let app = uxide::headless::Headless::mount(Example);
app.type_text("Name", "Ada");
assert_eq!(app.texts(), ["Hello, Ada"]);
```

To do something on each change, read the signal in an `effect`. `Switch`, `Slider`, `Select` and the other [controls](controls.md) work the same way.

## Styles are properties

There is no CSS, no class, no style sheet and no Tailwind, on the web either. There are no margins: space between children is the `gap` of their parent. Numbers are points, without a unit. Something on top of something else goes into [`Layers`](motion.md#layers), not to an absolute position.

**Wrong.** ``no method named `class` found``:

```rust,compile_fail
# use uxide::prelude::*;
# #[component]
# fn Example() -> impl IntoView {
ux! { View { class: "p-4 bg-white", Text { "Hello" } } }
# }
```

**Wrong.** ``no method named `margin` found``:

```rust,compile_fail
# use uxide::prelude::*;
# #[component]
# fn Example() -> impl IntoView {
ux! { View { Text { "One" } View { margin: 8, Text { "Two" } } } }
# }
```

**Right:**

```rust
use uxide::prelude::*;

#[component]
fn Example() -> impl IntoView {
    ux! {
        View {
            padding: 16,
            gap: 8,
            background: Color::Surface,
            corner_radius: 12,
            Text { "One" }
            Text { "Two" }
        }
    }
}
# let app = uxide::headless::Headless::mount(Example);
# assert_eq!(app.texts(), ["One", "Two"]);
```

A style that you use often is a component of yours, and colors for the whole app are a [theme](theme.md).

## Conditions stand in `ux!` as they are

`if`, `if let`, `match` and `for` need no braces and no closure around them. In braces they are ordinary Rust, which runs once.

**Wrong.** It compiles, and "Closed" stays:

```rust
# use uxide::prelude::*;
#[component]
fn Door() -> impl IntoView {
    let open = signal(false);
    ux! {
        View {
            Button { on_click: move || open.set(true), "Open it" }
            {if open.get() { ux! { Text { "Open" } } } else { ux! { Text { "Closed" } } }}
        }
    }
}
# let app = uxide::headless::Headless::mount(Door);
# app.click("Open it");
# assert_eq!(app.texts(), ["Closed"]);
```

**Wrong.** A closure is not a view, as it is in Leptos:

```rust,compile_fail
# use uxide::prelude::*;
# #[component]
# fn Example() -> impl IntoView {
#     let open = signal(false);
ux! { View { {move || open.get().then(|| ux! { Text { "Open" } })} } }
# }
```

**Right:**

```rust
use uxide::prelude::*;

#[component]
fn Door() -> impl IntoView {
    let open = signal(false);
    ux! {
        View {
            Button { on_click: move || open.set(true), "Open it" }
            if open.get() { Text { "Open" } } else { Text { "Closed" } }
        }
    }
}

let app = uxide::headless::Headless::mount(Door);
app.click("Open it");
assert_eq!(app.texts(), ["Open"]);
```

## Lists are a `for` with a key

**Wrong.** An iterator is not a view, so neither the `map` of React Native nor that of Dioxus compiles:

```rust,compile_fail
# use uxide::prelude::*;
# #[component]
# fn Example() -> impl IntoView {
#     let names = signal(vec!["Ada", "Grace"]);
ux! { View { {names.get().into_iter().map(|name| ux! { Text { "{name}" } })} } }
# }
```

**Wrong.** The key belongs to the `for`, not to the element in it. ``no method named `key` found``:

```rust,compile_fail
# use uxide::prelude::*;
# #[component]
# fn Example() -> impl IntoView {
#     let people = signal(vec![(1, "Ada")]);
ux! { View { for (id, name) in people.get() { Row { key: id, Text { "{name}" } } } } }
# }
```

**Right.** `key: …,` is the first thing in the body:

```rust
use uxide::prelude::*;

#[component]
fn People() -> impl IntoView {
    let people = signal(vec![(1, "Ada"), (2, "Grace")]);
    ux! {
        View {
            for (id, name) in people.get() {
                key: id,
                Row { Text { "{name}" } }
            }
        }
    }
}
# let app = uxide::headless::Headless::mount(People);
# assert_eq!(app.texts(), ["Ada", "Grace"]);
```

A key keeps a row only as long as its item stays equal. An item that is different under the same key gets a **new row**, because a component runs once and an old row would show the old item. In React Native the same key means the same row, whatever is in it.

**Wrong.** It compiles, and the field loses the cursor after one letter: the letter changes the item, so the row is built again, with a new field:

```rust
# use uxide::prelude::*;
# thread_local! { static BUILT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) }; }
#[derive(Clone, PartialEq)]
struct User { id: u32, name: String }

#[component]
fn Users(users: Signal<Vec<User>>) -> impl IntoView {
    ux! {
        View {
            for user in users.get() {
                key: user.id,
                UserRow { user, users }
            }
        }
    }
}

#[component]
fn UserRow(user: User, users: Signal<Vec<User>>) -> impl IntoView {
#     BUILT.set(BUILT.get() + 1);
    let (id, name) = (user.id, signal(user.name));
    effect(move || {
        let name = name.get();
        users.update(|users| users.iter_mut().filter(|user| user.id == id).for_each(|user| user.name = name.clone()));
    });
    ux! { TextInput { value: name, placeholder: "Name" } }
}
# let users = signal(vec![User { id: 1, name: "Ada".to_string() }]);
# let app = uxide::headless::Headless::mount(move || ux! { Users { users } });
# let before = BUILT.get();
# assert!(app.type_text("Name", "Adam"));
# assert!(BUILT.get() > before, "the row is a new one");
```

**Right.** The loop goes over the ids alone, which stay equal, and the row reads its own item, once:

```rust
use uxide::prelude::*;

# thread_local! { static BUILT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) }; }
#[derive(Clone, PartialEq)]
struct User { id: u32, name: String }

#[component]
fn Users(users: Signal<Vec<User>>) -> impl IntoView {
    ux! {
        View {
            for id in users.with(|users| users.iter().map(|user| user.id).collect::<Vec<_>>()) {
                key: id,
                UserRow { id, users }
            }
        }
    }
}

#[component]
fn UserRow(id: u32, users: Signal<Vec<User>>) -> impl IntoView {
#     BUILT.set(BUILT.get() + 1);
    let own = users.with_untracked(|users| users.iter().find(|user| user.id == id).map(|user| user.name.clone()));
    let name = signal(own.unwrap_or_default());
    effect(move || {
        let name = name.get();
        users.update(|users| users.iter_mut().filter(|user| user.id == id).for_each(|user| user.name = name.clone()));
    });
    ux! { TextInput { value: name, placeholder: "Name" } }
}
# let users = signal(vec![User { id: 1, name: "Ada".to_string() }]);
# let app = uxide::headless::Headless::mount(move || ux! { Users { users } });
# assert!(app.type_text("Name", "Adam"));
# assert_eq!(BUILT.get(), 1, "the row stays");
# assert_eq!(users.with(|users| users[0].name.clone()), "Adam");
```

Rows that only show their item, or change it with a tap, can take the item itself.

For a long list there is `List`, the counterpart of `FlatList`. It scrolls by itself. Its rows are used again for other items, so `row` gets a **signal** with the index, and reads it in closures:

```rust
use uxide::prelude::*;

#[component]
fn Numbers() -> impl IntoView {
    ux! {
        List {
            count: 10_000,
            row: move |index: Signal<usize>| ux! { Text { "Row {index}" } },
        }
    }
}
# let app = uxide::headless::Headless::mount(Numbers);
# assert_eq!(app.list_counts(), [10_000]);
```

[Conditions and lists](conditions.md) has the details.

## No rules of hooks

`signal`, `memo` and `effect` are plain functions. They may stand in an `if`, in a loop or in a function of yours, in any order: nothing is found again by its position. An effect has no list of dependencies. It returns nothing, and `uxide::on_cleanup` says what happens at the end.

**Wrong.** `` cannot find function `use_effect` ``:

```rust,compile_fail
# use uxide::prelude::*;
# fn example(count: Signal<i32>) {
use_effect(move || storage::set("count", &count.get().to_string()));
# }
```

**Right:**

```rust
use uxide::prelude::*;

#[component]
fn Inputs(fields: usize) -> impl IntoView {
    // Signals in a loop: fine here, not allowed for hooks.
    let answers: Vec<_> = (1..=fields).map(|number| (number, signal(String::new()))).collect();
    let count = signal(0);
    effect(move || storage::set("count", &count.get().to_string()));
    uxide::on_cleanup(|| storage::remove("count"));
    ux! {
        View {
            for (number, answer) in answers {
                TextInput { value: answer, placeholder: format!("Answer {number}") }
            }
        }
    }
}
# let app = uxide::headless::Headless::mount(|| ux! { Inputs { fields: 3_usize } });
# assert!(app.type_text("Answer 3", "yes"));
# assert_eq!(app.stored("count").as_deref(), Some("0"));
```

An effect is not the place to load data or to compute a value from others: that is `query` and `memo`.

## Properties of a component

Every parameter is a property, and every property has to be there. There are no optional ones and no defaults. An attribute such as `#[prop(optional)]` of Leptos is an error.

**Wrong.** `` missing field `subtitle` in initializer of `Title` ``:

```rust,compile_fail
# use uxide::prelude::*;
#[component]
fn Title(text: String, #[prop(optional)] subtitle: Option<String>) -> impl IntoView {
    ux! { Text { "{text}" } if let Some(subtitle) = subtitle.clone() { Text { "{subtitle}" } } }
}

# #[component]
# fn Example() -> impl IntoView {
ux! { Title { text: "Orders" } }
# }
```

**Right:**

```rust
use uxide::prelude::*;

#[component]
fn Title(text: String, subtitle: Option<String>) -> impl IntoView {
    ux! { Text { "{text}" } if let Some(subtitle) = subtitle.clone() { Text { "{subtitle}" } } }
}

#[component]
fn Screen() -> impl IntoView {
    ux! {
        View {
            Title { text: "Orders", subtitle: None }
            Title { text: "Drafts", subtitle: "Only you see them".to_string() }
        }
    }
}
# let app = uxide::headless::Headless::mount(Screen);
# assert_eq!(app.texts(), ["Orders", "Drafts", "Only you see them"]);
```

A property is a plain value of one moment. For something that changes, the parameter is a signal, `count: Signal<i32>`, and you pass the signal: `Total { count }`, not `count: count.get()`.

## Children are a value

**Wrong.** In Leptos `children` is a function. Here it is a list of views, so `` expected function, found `Vec<Node>` ``:

```rust,compile_fail
# use uxide::prelude::*;
#[component]
fn Card(children: Children) -> impl IntoView {
    ux! { View { padding: 16, {children()} } }
}
```

**Right:**

```rust
use uxide::prelude::*;

#[component]
fn Card(children: Children) -> impl IntoView {
    ux! { View { padding: 16, {children} } }
}

let app = uxide::headless::Headless::mount(|| ux! { Card { Text { "Inside" } } });
assert_eq!(app.texts(), ["Inside"]);
```

A component that takes `children` needs at least one: `Card {}` does not compile.

## Async code needs no runtime

There is no `tokio` and no `reqwest` in an app. A handler is an `async` closure; elsewhere `spawn` starts async code.

**Wrong.** A closure that returns a future, as in Dioxus. ``expected `()`, found `async` block``:

```rust,compile_fail
# use uxide::prelude::*;
# #[component]
# fn Example() -> impl IntoView {
#     let status = signal(String::new());
ux! {
    Button {
        on_click: move || async move {
            sleep(500).await;
            status.set("Saved".to_string());
        },
        "Save"
    }
}
# }
```

**Right.** `async` stands in front of the closure:

```rust
use uxide::prelude::*;

#[component]
fn Example() -> impl IntoView {
    let status = signal(String::new());
    ux! {
        Button {
            on_click: async move || {
                sleep(500).await;
                status.set("Saved".to_string());
            },
            "Save"
        }
        Text { "{status}" }
    }
}

let app = uxide::headless::Headless::mount(Example);
app.click("Save");
app.advance(500);
assert_eq!(app.texts(), ["Saved"]);
```

Signals belong to the main thread. The compiler lets you move one into `std::thread::spawn` or `background`, but using it there panics with a message that says so. Move values in, and the result out: [Async code](async.md#long-computations).

## Data comes from a query

There is no `Suspense` and no loading in an effect. `query` gives a state to `match`, caches the answer and shares it between components:

```rust
use uxide::prelude::*;

#[component]
fn Names() -> impl IntoView {
    let names = query::<Vec<String>>("names", || Request::get("https://example.com/names"));
    ux! {
        match names.get() {
            Load::Loading => { Spinner {} }
            Load::Failed(error) => { Text { "{error}" } }
            Load::Ready(names) => { for name in names.clone() { Text { "{name}" } } }
        }
    }
}

let app = uxide::headless::Headless::mount(Names);
app.respond("https://example.com/names", Ok((200, r#"["Ada"]"#)));
assert_eq!(app.texts(), ["Ada"]);
```

[Data from a server](data.md) goes on from here.

## Screens are pushed

There is no `Router` element, no `Link` and no `navigation` object. `Stack` or `Tabs` is the root of the app, and functions open and close screens from any handler.

**Wrong.** The second argument of `push` is a closure, and so is the handler:

```rust,compile_fail
# use uxide::prelude::*;
# #[component]
# fn Details(id: u32) -> impl IntoView { ux! { Text { "Order {id}" } } }
# #[component]
# fn Example() -> impl IntoView {
ux! { Button { on_click: push("Order", ux! { Details { id: 7_u32 } }), "Open" } }
# }
```

**Right:**

```rust
use uxide::prelude::*;

#[component]
fn Details(id: u32) -> impl IntoView {
    ux! { Text { "Order {id}" } Button { on_click: pop, "Back" } }
}

#[component]
fn App() -> impl IntoView {
    ux! {
        Stack {
            title: "Orders",
            Button { on_click: || push("Order", || ux! { Details { id: 7_u32 } }), "Open" }
        }
    }
}

let app = uxide::headless::Headless::mount(App);
app.click("Open");
assert_eq!(app.pushed_titles(), ["Order"]);
```

An app that needs addresses, for links and for the browser, describes them once with [`routes`](navigation.md) and opens them with `go`.

## The start of the app

`dioxus::launch(App)`, `mount_to_body(App)` and `AppRegistry` become a function in `src/lib.rs`:

```rust
use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    ux! { Text { "Hello" } }
}

#[uxide::main(ios, android, web)]
fn main() {
    uxide::launch(App);
}
```

If the compiler says something else than this page: [Errors](../reference/errors.md) has every message of Uxide.
