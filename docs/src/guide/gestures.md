# Gestures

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
| `on_swipe: ("Delete", \|index\| …)` | `List` | A row is swiped to its start |
| `on_refresh: \|\| …` | `List`, `ScrollView` | The content is pulled down at its top |

- With a [query](data.md), refreshing is `on_refresh: move || todos.refetch(), refreshing: move || todos.fetching()`. Without `refreshing` the wheel turns for a moment.
- Not everybody can make a gesture, or finds it. Screen readers offer the name of a swipe as an action, and in a browser a button with it appears at the end of the row. For a long press and a drag offer another way yourself, such as a button with a menu.
- A mouse cannot pull. Show a button for loading again where [`wide()`](wide.md) is true.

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
