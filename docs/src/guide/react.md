# Coming from React

This page is for people who know React: what has another name in Uxide, and which habits break. Much is familiar: components, properties, one-way data, a cache for the server. One thing is different, and it explains all the others:

> **A component runs once.** It does not run again when state changes. A signal knows which text, property or `if` reads it, and changes only that.

There is no virtual DOM, no list of dependencies, and nothing to memoize.

## What becomes what

| React | Uxide |
|---|---|
| `const [n, setN] = useState(0)` | `let n = signal(0);` then `n.get()`, `n.set(1)`, `n.update(\|n\| *n += 1)` |
| `useMemo(() => …, [a, b])` | `memo(move \|\| …)`, which finds out by itself what it depends on |
| `useEffect(() => …, [a])` | `effect(move \|\| …)`, only for things outside the screen |
| the function that an effect returns | `uxide::on_cleanup(…)` |
| `useCallback`, `React.memo` | not needed |
| `useRef` for a value | a plain variable, or `stored(…)` |
| `useContext`, a provider | `use_context::<T>()`, `provide_context(value)` |
| `{open && <Menu/>}` | `if open.get() { Menu {} }` |
| `{a ? <A/> : <B/>}` | `if a.get() { A {} } else { B {} }`, or `match` |
| `items.map(i => <Row key={i.id}/>)` | `for item in items.get() { key: item.id, Row { item } }` |
| `children` | `children: Children` |
| `className`, `StyleSheet` | properties: `padding: 16, background: Color::Surface` |
| `<div onClick>`, `<Pressable>` | `View { on_click: … }` |
| `<FlatList>` | `List` |
| `useQuery`, `useMutation`, `invalidateQueries` of TanStack Query | `query`, `mutation`, `invalidate` |
| React Router, Expo Router | `Stack`, `Tabs`, `push`, `routes` |
| Testing Library | `Headless`, and `uxide test` for real devices |

A `key` does less than in React: a row whose item has changed is a new row, also under the same key. If a row edits its item, loop over the ids: [the wrong and the right form](differences.md#lists-are-a-for-with-a-key).

## The habits that break

**Computing in the body.** This runs once and never again:

```rust
# use uxide::prelude::*;
# #[component]
# fn Example() -> impl IntoView {
#     let count = signal(1);
let double = count.get() * 2; // stays 2 for ever
let double = memo(move || count.get() * 2); // follows count
#     ux! { Button { on_click: move || count.set(4), "{double}" } }
# }
# let app = uxide::headless::Headless::mount(Example);
# app.click("2");
# assert_eq!(app.buttons(), ["8"]);
```

**Passing a value where a signal is meant.** `Total { count: count.get() }` hands over the number of this moment. `Total { count }` hands over the signal, and the component follows it. Inside an `if`, `match` or `for` of `ux!`, `get()` is right: the block is made again.

**A property that should follow.** `disabled: name.get().is_empty()` is read once; `disabled: move || name.get().is_empty()` follows. A text with a signal, `"Hello, {name}"`, follows by itself.

**An effect that sets state from state.** Use `memo`. An effect is for storage, a title, a sound.

**Loading in an effect.** Use `query`: it caches, shares and retries.

**Early return.** `if loading { return … }` in the body decides once. Put the `if` or `match` into `ux!`.

## The Rust you need

- `let x = …;` is `const`; `let mut x` can change. State lives in signals, so `mut` is rare.
- `|a| a + 1` is `(a) => a + 1`. `move` in front hands the closure the values it uses. Write it for every handler and for everything that follows a signal.
- Signals can be copied, so any number of closures can use one. A `String` or a `Vec` moves into the first closure that takes it. Use `.clone()` before the second, or `let name = stored(name);` once.
- There is no `null`. An `Option<T>` is `Some(value)` or `None`: `if let Some(user) = user.get() { … }`.
- What can fail gives a `Result<T, E>`, which is `Ok(value)` or `Err(error)`. There is no `throw`.
- `"text"` is a `&str`, a borrowed text; `String` owns it. `"text".to_string()` makes one of the other. Properties take both.
- `struct` is an `interface` with data, `enum` a union of cases that `match` takes apart, and the compiler sees to it that you forget none.

## A list with a form

The whole thing: typing, adding with a return, a filter, and rows that keep their state.

```rust
use uxide::prelude::*;

#[derive(Clone, PartialEq)]
struct Todo {
    id: u32,
    title: String,
    done: bool,
}

#[component]
fn TodoRow(todo: Todo, toggle: Signal<Option<u32>>) -> impl IntoView {
    let Todo { id, title, done } = todo;
    ux! {
        Row {
            on_click: move || toggle.set(Some(id)),
            padding: 12,
            Text { grow: 1, "{title}" }
            Text { text: if done { "✓" } else { "" } }
        }
    }
}

#[component]
fn Todos() -> impl IntoView {
    let todos = signal(Vec::<Todo>::new());
    let draft = signal(String::new());
    let open_only = signal(false);

    // A derived value, like useMemo without the list.
    let shown = memo(move || {
        let todos = todos.get();
        todos.into_iter().filter(|todo| !open_only.get() || !todo.done).collect::<Vec<_>>()
    });

    let add = move || {
        let title = draft.get().trim().to_string();
        if title.is_empty() {
            return;
        }
        todos.update(|todos| {
            let id = todos.len() as u32 + 1;
            todos.push(Todo { id, title, done: false });
        });
        draft.set(String::new());
    };

    // A child tells its parent through a signal, or through a context.
    let toggle = signal(None);
    effect(move || {
        if let Some(id) = toggle.get() {
            todos.update(|todos| {
                for todo in todos.iter_mut().filter(|todo| todo.id == id) {
                    todo.done = !todo.done;
                }
            });
        }
    });

    ux! {
        ScrollView {
            padding: 16,
            gap: 12,
            Row {
                gap: 8,
                TextInput { grow: 1, value: draft, placeholder: "New todo", on_submit: add }
                Button { on_click: add, disabled: move || draft.with(|draft| draft.trim().is_empty()), "Add" }
            }
            Row { align: Align::Center, Text { grow: 1, "Open only" } Switch { value: open_only, label: "Open only" } }
            for todo in shown.get() {
                key: todo.id,
                TodoRow { todo, toggle }
            }
            if shown.with(Vec::is_empty) { Text { "Nothing to do" } }
        }
    }
}

// And its test, without a browser:
use uxide::headless::Headless;

let app = Headless::mount(Todos);
app.type_text("New todo", "Learn Uxide");
app.click("Add");
assert!(app.texts().contains(&"Learn Uxide".to_string()));
```

Next: [State](state.md) has the rules of signals in full, [Conditions and lists](conditions.md) the ones of `ux!`, and the [tutorial](../tutorial/index.md) builds a whole app. If you have an Expo app already, see [Moving an Expo app](expo.md).
