# 5. A second screen

This chapter adds a second screen: the arrow in a row opens it, with a note and a button to remove the thing. So far the app has one screen, with a list that is [kept on the device](4-storage.md).

This is the whole file now ([5.rs](https://github.com/k18k/uxide/blob/main/examples/shopping/chapters/5.rs) in the repository):

```rust,ignore (a file of examples/shopping, where it is tested)
{{#include ../../../examples/shopping/chapters/5.rs}}
```

## Opening and closing

`push("Milk", move || ux! { Details { item } })` puts a new screen on top of the `Stack`. The way back is there by itself: the arrow in the title bar, the gesture of the phone, the button of the browser. `pop()` goes back from code.

## One place for the data

Now three components change the list. Instead of handing the signal through every one, `App` calls `provide_context(Shopping::load())`, and any component below takes it with `use_context::<Shopping>()`.

`Shopping` also holds what can be done with the list: `add`, `change`, `remove`. The screens say what they want, and the details are in one place.

## Old data

The new field `note` has `#[serde(default)]`: lists saved before have no notes, and get empty ones instead of being thrown away.

## Try

Give the screens addresses, so that a link can open a thing: [Screens](../guide/navigation.md) shows how, and [hot reload](../guide/hot-reload.md) then keeps the screen open while you change its code.
