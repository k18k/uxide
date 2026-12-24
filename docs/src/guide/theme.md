# Theme

Set the look of the app once. Every color has a light and a dark value:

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
