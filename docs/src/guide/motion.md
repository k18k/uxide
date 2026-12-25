# Layers and motion

## Layers

`Layers` puts its children on top of each other, the first at the bottom. All of them are as large as the largest. To place something in a corner, make the layer a `View` and use `align` and `justify`:

```rust
use uxide::prelude::*;

#[component]
fn Notes() -> impl IntoView {
    let count = signal(0);
    ux! {
        Layers {
            ScrollView {
                padding: 20,
                Text { "{count} notes" }
            }
            View {
                padding: 24,
                align: Align::End,
                justify: Justify::End,
                View {
                    padding: 18,
                    corner_radius: 30,
                    background: Color::Accent,
                    on_click: move || count.update(|count| *count += 1),
                    Icon { path: icons::PLUS, color: Color::OnAccent }
                }
            }
        }
    }
}
# let app = uxide::headless::Headless::mount(Notes);
# assert_eq!(app.texts(), ["0 notes"]);
```

The empty parts of a layer let taps through to what is below, and so do texts, pictures and icons. A layer with an `on_click` catches them.

## Moving

These properties change how an element looks without moving its neighbours. All of them can be reactive:

| Property | |
|---|---|
| `opacity` | 0 to 1 |
| `offset_x`, `offset_y` | Points to the right, and down |
| `scale` | 1 is the natural size |
| `rotate` | Degrees, clockwise |

With `animate`, a change of them or of the `background` takes that many milliseconds instead of happening at once:

```rust
use uxide::prelude::*;

#[component]
fn Menu() -> impl IntoView {
    let open = signal(false);
    ux! {
        View {
            Button { on_click: move || open.update(|open| *open = !*open), "Menu" }
            Icon { path: icons::CHEVRON_DOWN, rotate: move || if open.get() { 180 } else { 0 }, animate: 200 }
            if open { View { appear: Appear::Rise, Text { "Settings" } } }
        }
    }
}
# let app = uxide::headless::Headless::mount(Menu);
# app.click("Menu");
# assert_eq!(app.texts(), ["Settings"]);
```

`appear` says how an element comes on screen: `Appear::Fade`, `Appear::Rise` or `Appear::Grow`. It takes 250 milliseconds, or the time in `animate`.

The platforms do the drawing, so a busy app does not make the motion stutter. It is left out for people who asked their system for less motion. Elements that go away, and changes of size or place in the layout, are not animated yet.
