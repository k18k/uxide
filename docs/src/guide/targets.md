# Components for some targets

This page shows how a component says where it can be used, and what is there instead. Since the next version.

A component without a list is for every target: `ios`, `android`, `web`, `gtk` and `mac`. With a list it is for these only:

```rust
use uxide::prelude::*;

#[component(ios, android)]
fn Shake() -> impl IntoView {
    ux! { Text { "Shake the phone to undo" } }
}

#[component(not(web))]
fn Backup() -> impl IntoView {
    ux! { Button { on_click: || {}, "Write a backup" } }
}

#[component]
fn Help() -> impl IntoView {
    ux! {
        View {
            Shake {} else { Text { "Press Ctrl+Z to undo" } }
            Backup {} else {}
        }
    }
}
```

What stands behind `else` takes its place on the other targets; `else {}` shows nothing. Without an `else` the compiler refuses the component there, so you hear about it before your users do. The code of a component is left out of an app for another target.

## What a component needs

A component that uses something a target does not have, such as a [module without code for it](modules.md#platforms-without-the-module) or the element `Lottie` on Linux, does not compile for that target. There are three ways on:

- say what happens without it, right there: `.or(…)` for a call, `else { … }` for an element;
- take the target from the list of your component, with `#[component(not(gtk))]`. Then whoever uses it has to say what takes its place;
- take the target from `platforms` in `uxide.toml`, if the app is not for it.

When the missing part arrives later, put the target back into the list. The rest of the app stays as it is.

## Another start for each target

The first component of an app is one like the others:

```rust
use uxide::prelude::*;

#[component(gtk)]
fn Desk() -> impl IntoView {
    ux! { Text { "Two areas and a menu" } }
}

#[component(not(gtk))]
fn Pocket() -> impl IntoView {
    ux! { Text { "One screen after the other" } }
}

#[component]
fn App() -> impl IntoView {
    ux! { Desk {} else { Pocket {} } }
}
```

A Mac shows [the views of iOS](desktop.md#macos) with the controls of the Mac, and is a target of its own: `#[component(ios)]` is not for it. Write `#[component(ios, mac)]` for both.

## In tests

`cargo test` stands for every target, so a component is there whatever its list says, and what is behind `else` is not.
