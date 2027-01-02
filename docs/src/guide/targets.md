# Components for some targets

This page shows how an app says what it is for, how a component says where it can be used, and what is there instead.

## The platforms of an app

The function that starts the app has the list. Since 0.12; before that it was in `uxide.toml`.

```rust
# use uxide::prelude::*;
# #[component]
# fn App() -> impl IntoView {
#     ux! { Text { "Hello" } }
# }
#[uxide::main(ios, android, web)]
fn main() {
    uxide::launch(App);
}
```

There are `ios`, `android`, `web`, `gtk` for Linux, `windows` and `mac`. The compiler compares everything in the app with this list: a [module](modules.md#platforms-without-the-module) that has no code for one of them needs a fallback, and a component that is not for all of them an `else`. **It does not matter for which platform you compile at the moment.** Whoever works on the Android app hears at once what is missing for the web:

```text
error[E0277]: this does not work on `web`, and the app is for it
   |     Contacts::pick_phone().then(move |picked| name.set(picked));
   |                            ^^^^ needs a fallback here
```

`uxide run web` in an app that is not for the web stops before it compiles anything, and names the line with the list.

Two things are only found when the other platform is compiled, as `uxide check` does for each in the list: code of your own behind `#[cfg(…)]`, and a component inside of an `else` that is not for the rest of the platforms.

## A component with a list

Since 0.5.

A component without a list is for every target: `ios`, `android`, `web`, `gtk`, `windows` and `mac`. With a list it is for these only:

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

What stands behind `else` takes its place on the other targets; `else {}` shows nothing. Without an `else` the compiler refuses the component if the app is for one of them, so you hear about it before your users do. Inside of a component with a list only that list counts: in `Shake` above, a module for phones needs no fallback. The code of a component is left out of an app for another target.

## What a component needs

A component that uses something a target does not have, such as a [module without code for it](modules.md#platforms-without-the-module) or the element `Lottie` on Linux, does not compile in an app that is for that target. There are three ways on:

- say what happens without it, right there: `.or(…)` for a call, `else { … }` for an element;
- take the target from the list of your component, with `#[component(not(gtk))]`. Then whoever uses it has to say what takes its place;
- take the target from `#[uxide::main(…)]`, if the app is not for it.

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

A Mac shows [the views of iOS](mac.md) with the controls of the Mac, and is a target of its own: `#[component(ios)]` is not for it. Write `#[component(ios, mac)]` for both.

## In tests

`cargo test` stands for every target, so a component is there whatever its list says, and what is behind `else` is not.
