# 6. Make it look like yours

Three things are new in this version: colors, a round button, and motion.

```rust,ignore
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

Run `uxide test web`: the tests of the last chapters still pass, on a page that looks different. They look for what the user sees, not for how it is made.
