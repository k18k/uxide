# Layers and motion

This page shows how to put elements on top of each other, and how to move them, fade them and let them come and go.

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
| `flip` | Degrees around the line from top to bottom, like a card. At 90 only the edge is seen: change the content there, and go back to 0. Since 0.2. |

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

`disappear` does the same for an element that an `if`, a `match` or a `for` takes away. Its space is free at once, and it can no longer be tapped. Since 0.1.2.

## Again and again

`spin` turns an element, and `pulse` lets it fade and come back, without an end. Both take the milliseconds of one round, and 0 stops them. Since 0.2.

```rust
use uxide::prelude::*;

#[component]
fn Recording(is_on: Signal<bool>) -> impl IntoView {
    ux! {
        Row {
            gap: 8, align: Align::Center,
            View { width: 10, height: 10, corner_radius: 5, background: Color::Danger, pulse: move || if is_on.get() { 1200 } else { 0 } }
            Text { "Recording" }
        }
    }
}
# let app = uxide::headless::Headless::mount(|| ux! { Recording { is_on: signal(true) } });
# assert_eq!(app.texts(), ["Recording"]);
```

The platform does this by itself. A timer that changes `rotate` would wake your app for every picture.

## Frame by frame

What no property describes can be calculated: `on_frame` runs before each new frame, for as long as its component is there. It gets the time when the frame began, in milliseconds. Since 0.2.

```rust
use uxide::prelude::*;

/// Moves like something heavy on a spring.
#[component]
fn Follower(target: Signal<f64>) -> impl IntoView {
    let (place, speed, last) = (signal(0.0), signal(0.0), signal(None));
    on_frame(move |time| {
        let passed = ((time - last.get().unwrap_or(time)) / 1_000.0).min(0.05);
        last.set(Some(time));
        let force = (target.get() - place.get()) * 170.0 - speed.get() * 26.0;
        speed.update(|speed| *speed += force * passed);
        place.update(|place| *place += speed.get() * passed);
    });
    ux! { View { offset_x: move || place.get(), width: 40, height: 40, corner_radius: 20, background: Color::Accent } }
}
# let place = signal(80.0);
# let app = uxide::headless::Headless::mount(move || ux! { Follower { target: place } });
# app.advance(1_000);
```

- Calculate with the time that has passed, as the example does: some screens show 60 frames in a second, others 120.
- Signals changed in it update each view once for the frame.
- It stops while the app is in the background. Every frame costs battery, so put the component into an `if` that is there only while something moves.
- In async code `next_frame().await` waits for one frame.
- In a test `app.advance(100)` brings a frame every 16 milliseconds.

This runs in your code, so work that takes long makes it stutter. Where `animate` is enough, it is the better choice.

### Less motion

People can ask their system for less motion. `animate` and `appear` follow that by themselves, but not what you calculate: ask `reduced_motion()`, and go to the end at once. It is reactive. Since the next version.

```rust
use uxide::prelude::*;

/// A bar that grows to its goal.
async fn grow(shown: Signal<f64>, goal: f64) {
    let start = next_frame().await;
    while shown.get() < goal && !reduced_motion() {
        shown.set(goal * ((next_frame().await - start) / 900.0).min(1.0));
    }
    shown.set(goal);
}
# let shown = signal(0.0);
# let app = uxide::headless::Headless::mount(move || { spawn(grow(shown, 80.0)); "" });
# app.set_reduced_motion(true);
# app.advance(32);
# assert_eq!(shown.get(), 80.0);
```

Tests change it with `app.set_reduced_motion(true)`. Android before 13 and Windows tell of a change when the user comes back to the app.

## Making room

With `animate_layout` on a container its children glide to their new places, in that many milliseconds, when an `if` or a `for` in it changes. Since 0.1.2.

```rust
use uxide::prelude::*;

#[component]
fn Tasks(tasks: Signal<Vec<String>>) -> impl IntoView {
    ux! {
        View {
            gap: 8, animate_layout: 250,
            for task in tasks.get() {
                key: task.clone(),
                View { padding: 12, background: Color::Surface, appear: Appear::Fade, disappear: Appear::Fade, Text { "{task}" } }
            }
        }
    }
}
# let app = uxide::headless::Headless::mount(|| ux! { Tasks { tasks: signal(vec!["Water the plants".to_string()]) } });
# assert_eq!(app.texts(), ["Water the plants"]);
```

The rows need a [key](conditions.md#keys): without one, all of them are new. Only places are animated, not sizes, and the rows of a `List` are not.

The platforms do the drawing, so a busy app does not make the motion stutter. It is left out for people who asked their system for less motion.

## What is missing

`animate` does not work for sizes: change a `width` or a `height` in `on_frame` instead. The way one screen replaces another is the platform's own and cannot be changed.
