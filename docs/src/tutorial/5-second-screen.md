# 5. A second screen

The arrow in a row opens a screen for that thing, with a note and a button to remove it.

```rust,ignore
{{#include ../../../examples/shopping/chapters/5.rs}}
```

## Opening and closing

`push("Milk", move || ux! { Details { item } })` puts a new screen on top of the `Stack`. The way back is there by itself: the arrow in the title bar, the gesture of the phone, the button of the browser. `pop()` goes back from code.

## One place for the data

Now three components change the list. Instead of handing the signal through every one, `App` calls `provide_context(Shopping::load())`, and any component below takes it with `use_context::<Shopping>()`.

`Shopping` also holds what can be done with the list: `add`, `change`, `remove`. The screens say what they want, and the details are in one place.

## Old data

The new field `note` has `#[serde(default)]`: lists saved in the last chapter have no notes, and get empty ones instead of being thrown away.

## Try

Give the screens addresses, so that a link can open a thing: [Screens](../guide/navigation.md) shows how, and [hot reload](../guide/hot-reload.md) then keeps the screen open while you change its code.
