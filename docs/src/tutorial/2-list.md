# 2. A list that changes

This chapter adds a field and a button that put things on the list. So far the app has [one screen](1-first-screen.md), which says that the list is empty.

This is the whole file now ([2.rs](https://github.com/k18k/uxide/blob/main/examples/shopping/chapters/2.rs) in the repository):

```rust,ignore (a file of examples/shopping, where it is tested)
{{#include ../../../examples/shopping/chapters/2.rs}}
```

## Signals

`let draft = signal(String::new());` creates a **signal**: a value that the screen can follow. `String::new()` is an empty text.

- `draft.get()` reads it, `draft.set(…)` replaces it, `items.update(|items| …)` changes it where it is.
- Whatever reads a signal inside `ux!` follows it. When `items` changes, only the rows are made again. The function `App` runs **once**; it does not run again for a change.

`TextInput { value: draft, … }` is tied to the signal in both directions: typing changes `draft`, and `draft.set(String::new())` empties the field.

## Handlers

`let add = move || { … };` is a **closure**: a small function in a variable. `|| ` holds its arguments, here none. `move` hands it the signals it uses. The button runs it on a click, and the field when the user presses return.

`if` and `for` work inside `ux!` too. `items.with(Vec::is_empty)` looks into the list without copying it.

## Try

Show how many things are on the list, with `Text { text: move || format!("{} things", items.with(Vec::len)) }`. The closure makes the text follow the signal. What happens without `move ||`?
