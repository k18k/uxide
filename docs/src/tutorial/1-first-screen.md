# 1. A first screen

This chapter creates the app of the [tutorial](index.md) and gives it a first screen. It needs the `uxide` command from [Get started](../start.md).

```bash
uxide new shopping
```

```bash
cd shopping && uxide run web --watch
```

The browser opens with a counter. Leave the command running: it shows every change as soon as you save.

Open `src/lib.rs` and replace everything in it with this ([1.rs](https://github.com/k18k/uxide/blob/main/examples/shopping/chapters/1.rs) in the repository):

```rust,ignore (a file of examples/shopping, where it is tested)
{{#include ../../../examples/shopping/chapters/1.rs}}
```

Save, and look at the browser.

## What it says

- `use uxide::prelude::*;` makes the names of Uxide known in this file.
- `fn App()` is a **component**: a function that describes a part of the screen. `#[component]` marks it, and `impl IntoView` says that something to show comes out.
- Inside `ux! { … }` you write what to show. An **element** has a name and braces. `title: "Shopping",` is a **property** of the `Stack`; elements inside the braces are its children.
- A `Stack` is a screen with a title bar. A `View` puts its children below each other, with `gap` between them and `padding` around them.
- `Color::SecondaryText` is a role, not a fixed color. It has a value for light and for dark mode.
- `main` starts the app with `App` on the screen.

## The test

The part below `#[uxide::tests]` uses the app like a person would. Stop `uxide run` with Ctrl-C, or open a second terminal, and run it:

```bash
cargo test
```

It needs neither a browser nor a phone, so it takes no time. `uxide test web` runs the same test in a real browser, without a window.

## Try

Change a text. Put a third `Text` below the others. Misspell `padding` and read what the compiler says: it names the place and often the solution.
