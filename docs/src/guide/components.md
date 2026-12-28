# Components

This page shows how to write a component: a function marked `#[component]` that returns what to show.


```rust
use uxide::prelude::*;

#[component]
fn Greeting(name: String) -> impl IntoView {
    ux! {
        Text { font_size: 20, "Hello, {name}!" }
    }
}

#[component]
fn Screen() -> impl IntoView {
    ux! {
        View {
            padding: 24,
            Greeting { name: "Ada" }
            Greeting { name: "Grace" }
        }
    }
}
# let app = uxide::headless::Headless::mount(Screen);
# assert_eq!(app.texts(), ["Hello, Ada!", "Hello, Grace!"]);
```

Its parameters become properties. All of them are required, and values are converted with `Into`, so `"Ada"` works for a `String`. A plain number is an `i32` to Rust: for a `u32` property write `7u32`.

There are no optional properties and no default values. For something that may be missing take an `Option`: `note: "Hi".to_string()` fits an `Option<String>`, and `note: None` says that there is none.

A component from another file needs one import, `use crate::ui::Greeting;`. Its properties are a struct of the same name, so a component cannot be called like a type in the same place: for `struct Order` call it `OrderView`. Since 0.1.2; before, the properties were a type of their own to import.

A component can also return several elements side by side. They take their places in the element around it. Since 0.1.2.

```rust
use uxide::prelude::*;

#[component]
fn Entry(label: String, value: String) -> impl IntoView {
    ux! {
        Text { font_size: 11, color: Color::SecondaryText, "{label}" }
        Text { "{value}" }
    }
}
# let app = uxide::headless::Headless::mount(|| ux! { View { gap: 4, Entry { label: "Name", value: "Ada" } } });
# assert_eq!(app.texts(), ["Name", "Ada"]);
```

## It runs once

This is the most important thing to know about Uxide. The function builds the views and never runs again. What changes later are single properties, each tied to the signals it reads:

```rust
use uxide::prelude::*;

#[component]
fn Price() -> impl IntoView {
    let count = signal(1);
    let fixed = count.get() * 10;               // computed once, stays 10
    let total = memo(move || count.get() * 10); // follows count

    ux! {
        View {
            Text { "Fixed: {fixed}" }
            Text { "Total: {total}" }
            Button { on_click: move || count.update(|n| *n += 1), "More" }
        }
    }
}

let app = uxide::headless::Headless::mount(Price);
app.click("More");
assert_eq!(app.texts(), ["Fixed: 10", "Total: 20"]);
```

## Inside `ux!`

| You write | It means |
|---|---|
| `padding: 24` | A property, set once |
| `disabled: move \|\| busy.get()` | A property that follows signals |
| `on_click: move \|\| …` | A handler |
| `"Count: {count}"` | The text. It follows the signals it names. |
| `Text { … }` | A nested element or component |
| `{expression}` | Any view made elsewhere |
| `if`, `if let`, `match`, `for` | [Parts that come and go](conditions.md) |

Text works like `format!`: `"{price:.2}"` formats a number, and `{{` writes a brace. A constant can stand there too, `"{count} of {MOST}"`. Since 0.3.

If you know Leptos, `ux!` is the counterpart of `view!`.

## Nested elements

What you nest inside a component arrives as `children`:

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

let card = ux! {
    Card {
        title: "Weather",
        Text { "Sunny, 24°" }
    }
};
# let app = uxide::headless::Headless::mount(move || card);
# assert_eq!(app.texts(), ["Weather", "Sunny, 24°"]);
```

## Passing something that changes

A component receives plain values. To let it follow a change, pass the signal itself:

```rust
use uxide::prelude::*;

#[component]
fn Total(count: Signal<i32>) -> impl IntoView {
    ux! { Text { "Total: {count}" } }
}

#[component]
fn Basket() -> impl IntoView {
    let count = signal(2);
    ux! {
        Total { count } // short for `count: count`
        Button { on_click: move || count.update(|n| *n += 1), "More" }
    }
}
# let app = uxide::headless::Headless::mount(Basket);
# app.click("More");
# assert_eq!(app.texts(), ["Total: 3"]);
```

Signals are small and `Copy`, so you can hand one to as many components and closures as you like.

## Passing a handler

A component takes a handler as a `Handler`, and any closure becomes one. Since the next version.

```rust
use uxide::prelude::*;

#[component]
fn Remove(name: String, on_remove: Handler) -> impl IntoView {
    ux! { Button { on_click: move || on_remove.run(), "Remove {name}" } }
}

#[component]
fn Page() -> impl IntoView {
    let removed = signal(false);
    ux! {
        View {
            Remove { name: "Ada", on_remove: move || removed.set(true) }
            if removed.get() { Text { "Removed" } }
        }
    }
}
# let app = uxide::headless::Headless::mount(Page);
# app.click("Remove Ada");
# assert_eq!(app.texts(), ["Removed"]);
```
