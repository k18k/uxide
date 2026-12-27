# 6. Make it look like yours

This chapter gives the app colors, a round button and motion. So far it has a list that is kept on the device, and [a screen for each thing](5-second-screen.md). What it does stays the same.

This is the finished file ([lib.rs](https://github.com/k18k/uxide/blob/main/examples/shopping/src/lib.rs) in the repository):

```rust,ignore (a file of examples/shopping, where it is tested)
{{#include ../../../examples/shopping/src/lib.rs}}
```

## Colors

`set_theme` gives the roles new colors, each for light and for dark mode. The rest of the app does not change, since it only names roles. Switch your computer to dark mode and look.

## A button of your own

The round button is a `View` with `on_click`, a background and an `Icon`. It has no text, so `label: "Add"` is its name, for screen readers and for tests. Forget it, and the compiler warns you.

## Motion

`animate_layout: 250` lets the rows glide to their new places, in 250 milliseconds.

## Name and icon

The name under the icon is in `uxide.toml`. Replace `assets/icon.png` with a square picture of at least 1024 pixels, and every size is made from it.

## Try

Run `uxide test web`: the tests it runs are the same as before the change, and they still pass on a page that looks different. They look for what the user sees, not for how it is made.
