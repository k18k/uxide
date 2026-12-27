# Theme

This page shows how to set the colors and the fonts of an app once, for light and for dark mode. Every color has a value for each:

```rust
use uxide::prelude::*;

set_theme(
    Theme::new()
        .color(Color::Accent, 0xC2410C, 0xFB923C)
        .color(Color::Surface, 0xF5F5F4, 0x1C1917)
        .custom("brand", 0x0F766E, 0x5EEAD4)
        .font("Inter"),
);

let title = ux! { Text { color: Color::Custom("brand"), "Hello" } };
```

Elements name colors by their role, so they follow the theme and dark mode. A role you do not set uses the platform's own color.

| Role | For |
|---|---|
| `Text`, `SecondaryText` | Main and less prominent text |
| `Background` | The screen |
| `Surface` | Cards and grouped content |
| `Accent`, `OnAccent` | Buttons and links, and what is drawn on them |
| `Success`, `Warning`, `Danger` | Confirmations, warnings, errors |
| `Separator` | Thin lines and borders |
| `Custom("name")` | Your own |

`Color::hex(0xFF8800)` is a fixed color. It stays the same in dark mode.

## See-through colors

`Color::Clear` is no color at all, for a background that comes and goes. Any other color can be see-through and still follows the theme. Since 0.1.2.

```rust
use uxide::prelude::*;

const CHOSEN: Color = Color::Accent.alpha(0.15);

#[component]
fn Room(name: String, chosen: Signal<bool>) -> impl IntoView {
    ux! {
        View { padding: 12, background: move || if chosen.get() { CHOSEN } else { Color::Clear },
            Text { "{name}" }
        }
    }
}
```

`Color::rgba(0, 0, 0, 0.4)` is a fixed one. In a theme `.custom_alpha("scrim", 0x000000, 0.4, 0x000000, 0.6)` gives a color of your own a different strength in dark mode. `opacity` on an element is something else: its content fades too.

## Gradients

A `background` takes a gradient wherever it takes a color. Since 0.1.2.

```rust
use uxide::prelude::*;

const VIOLET: Color = Color::hex(0x7C3AED);

let card = ux! {
    View {
        background: Gradient::diagonal([VIOLET, Color::Accent]), corner_radius: 16, padding: 24,
        Text { color: Color::WHITE, "Premium" }
    }
};

// Makes a text on a picture readable: nothing down to the middle, then darker.
let shade = Gradient::vertical([(0.5, Color::Clear), (1.0, Color::BLACK.alpha(0.6))]);
```

There are `vertical`, `horizontal`, `diagonal`, `rising` and `radial`. The colors are spread evenly, or reached at the places you give, from 0 to 1. They follow the theme and dark mode. The platform draws them: `CAGradientLayer` on iOS, a `Shader` on Android, CSS in a browser.

A background that switches between a color and a gradient needs one type for both:

```rust
use uxide::prelude::*;

#[component]
fn Tile(chosen: Signal<bool>) -> impl IntoView {
    ux! {
        View {
            background: move || match chosen.get() {
                true => Fill::from(Gradient::vertical([Color::Accent, Color::Success])),
                false => Fill::from(Color::Surface),
            },
            padding: 16,
            Text { "Tile" }
        }
    }
}
```

Shapes of a [`Canvas`](canvas.md) take gradients too, over the area of the shape.

## Light and dark

The app follows the device. To let the user choose:

```rust
use uxide::prelude::*;

#[component]
fn DarkMode() -> impl IntoView {
    let dark = signal(theme_mode() == Mode::Dark);
    effect(move || set_theme_mode(if dark.get() { Mode::Dark } else { Mode::System }));

    ux! {
        Row {
            Text { grow: 1, "Dark mode" }
            Switch { value: dark }
        }
    }
}
# let app = uxide::headless::Headless::mount(DarkMode);
# assert!(app.toggle(0));
# assert_eq!(theme_mode(), Mode::Dark);
```

Everything on the screen restyles itself. The choice is not remembered between starts; save it with [`storage`](device.md).

## Fonts

List the font files in [`uxide.toml`](../reference/config.md) and name the family in the theme:

```toml
[[font]]
family = "Inter"
weight = 400
file = "assets/fonts/Inter-Regular.ttf"

[[font]]
family = "Inter"
weight = 700
file = "assets/fonts/Inter-Bold.ttf"
```

`family` is the name the font file itself states. For one text only, use the `font` property of `Text`.
