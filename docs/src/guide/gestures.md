# Gestures

This page shows the gestures an app can hear: swiping a row, pulling down, resting a finger, dragging, pinching, and moving a row to another place. Since 0.1.2.

```rust
use uxide::prelude::*;

#[component]
fn Mail(letters: Signal<Vec<String>>) -> impl IntoView {
    let loading = signal(false);
    ux! {
        List {
            count: move || letters.with(Vec::len),
            row: move |index| ux! {
                Text { text: move || letters.with(|letters| letters.get(index.get()).cloned().unwrap_or_default()) }
            },
            on_swipe: ("Delete", move |index| letters.update(|letters| { letters.remove(index); })),
            on_refresh: move || loading.set(true),
            refreshing: move || loading.get(),
        }
    }
}

let app = uxide::headless::Headless::mount(|| ux! { Mail { letters: signal(vec!["Hi".into(), "Offer".into()]) } });
app.swipe_row(1);
assert_eq!(app.texts(), ["Hi"]);
app.pull_to_refresh();
assert!(app.is_refreshing());
```

| Property | On | |
|---|---|---|
| `on_long_press: \|\| …` | Containers | A finger rests for half a second. In a browser also the right mouse button and the menu key |
| `on_drag: \|drag: Drag\| …` | Containers | A finger or the mouse moves the container |
| `on_pinch: \|pinch: Pinch\| …` | Containers | Two fingers move apart or together. In a browser also on a trackpad, and the wheel of a mouse with Ctrl |
| `on_swipe: ("Delete", \|index\| …)` | `List` | A row is swiped to its start. There is one action for a row, and none in the other direction |
| `on_move: \|from, to\| …` | `List` | A finger rests on a row and takes it to another place |
| `on_refresh: \|\| …` | `List`, `ScrollView` | The content is pulled down at its top |

- With a [query](data.md), refreshing is `on_refresh: move || todos.refetch(), refreshing: move || todos.fetching()`. Without `refreshing` the wheel turns for a moment.
- Not everybody can make a gesture, or finds it. Screen readers offer the name of a swipe as an action, and in a browser a button with it appears at the end of the row. For a long press, a drag and a pinch offer another way yourself, such as a button with a menu.
- A mouse cannot pull. Show a button for loading again where [`wide()`](wide.md) is true.
- `on_swipe` and `on_move` are not for a list with [`columns`](conditions.md#side-by-side).

## Dragging

`Drag` has the way from the start in `x` and `y`, in points, and `done` when the finger lets go. Move the container along with `offset_x` and `offset_y`:

```rust
use uxide::prelude::*;

#[component]
fn Card(keep: Signal<Option<bool>>) -> impl IntoView {
    let x = signal(0.0);
    ux! {
        View {
            offset_x: move || x.get(),
            rotate: move || x.get() / 20.0,
            on_drag: move |drag: Drag| {
                x.set(if drag.done { 0.0 } else { drag.x });
                if drag.done && drag.x.abs() > 120.0 {
                    keep.set(Some(drag.x > 0.0));
                }
            },
            Text { "Swipe right to keep it" }
        }
    }
}
# let keep = uxide::global_signal(None);
# let app = uxide::headless::Headless::mount(move || ux! { Card { keep } });
# app.drag("Swipe right to keep it", 200.0, 0.0);
# assert_eq!(keep.get(), Some(true));
```

In something that scrolls only sideways movements are a drag; the others scroll.

## Pinching

`Pinch` has the `scale` since the start, 2 for fingers twice as far apart, and `done` when one lets go. Keep what the pinches before it have added up to:

```rust
use uxide::prelude::*;

#[component]
fn Photo(source: String) -> impl IntoView {
    let (kept, now) = (signal(1.0), signal(1.0));
    ux! {
        View {
            scale: move || kept.get() * now.get(),
            on_pinch: move |pinch: Pinch| {
                now.set(pinch.scale);
                if pinch.done {
                    kept.set((kept.get() * pinch.scale).clamp(1.0, 5.0));
                    now.set(1.0);
                }
            },
            Image { source: source, alt: "Our house", height: 300 }
        }
    }
}
# let app = uxide::headless::Headless::mount(|| ux! { Photo { source: "house.jpg" } });
# drop(app);
```

A container can have `on_drag` too. The second finger ends the drag.

## Putting a list in another order

`on_move` gets the old and the new index. Move the item in your data; if you don't, the row goes back.

```rust
use uxide::prelude::*;

#[component]
fn Songs(songs: Signal<Vec<String>>) -> impl IntoView {
    ux! {
        List {
            count: move || songs.with(Vec::len),
            row: move |index| ux! {
                Text { text: move || songs.with(|songs| songs.get(index.get()).cloned().unwrap_or_default()) }
            },
            on_move: move |from, to| songs.update(|songs| {
                let song = songs.remove(from);
                songs.insert(to, song);
            }),
        }
    }
}

let app = uxide::headless::Headless::mount(|| {
    ux! { Songs { songs: signal(vec!["One".into(), "Two".into(), "Three".into()]) } }
});
app.move_row(0, 2);
assert_eq!(app.texts(), ["Two", "Three", "One"]);
```

The list scrolls while a row is held at its edge. A mouse moves a row without resting first, and the keyboard with Alt and the arrow keys. VoiceOver and TalkBack can move rows too; the names of the actions on Android are `move_up` and `move_down` in `Words`.
