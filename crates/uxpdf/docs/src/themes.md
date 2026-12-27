# Themes and fonts

A theme has the colors, the fonts and the sizes of a document. Elements name what they need, such as `Color::ACCENT`, and the
theme says what that is:

```rust
use uxpdf::prelude::*;

#[pdf(theme = Theme::new(Color::hex(0x0B7285)))]
fn Report() {
    uxpdf! { Heading { color: Color::ACCENT, "In the color of the company" } }
}
```

The [playground](playground/) has a tab in which you can try colors, and writes the theme into the code.

| Color | What it is for |
|---|---|
| `Color::ACCENT` | What stands out |
| `Color::ON_ACCENT` | Texts on the accent: white, or dark if the accent is light |
| `Color::TEXT`, `Color::MUTED` | Texts, and quieter ones |
| `Color::LINE`, `Color::SURFACE` | Lines, and quiet backgrounds |

`Color::ACCENT.tint(0.1)` is a tenth of a color on white. Fixed colors are `Color::hex(0x1864AB)`, `Color::rgb(24, 100, 171)`,
`Color::BLACK`, `WHITE`, `GRAY`, `LIGHT_GRAY`, `RED`, `GREEN`, `BLUE` and `ORANGE`.

## What a theme can say

```rust
use uxpdf::prelude::*;

fn company() -> Theme {
    Theme::new(Color::hex(0x5F3DC4))
        .text(Color::hex(0x212529))
        .muted(Color::hex(0x868E96))
        .surface(Color::hex(0xF3F0FF))
        .heading_color(Color::ACCENT)
        .heading_sizes([2.2, 1.5, 1.2]) // multiples of the size of the text
        .font_size(10)
        .line_height(1.45)
        .table(TableLook::Lines)
}
```

Put it into a function or a crate of your own, and all documents look alike.

## A theme from the data

A document for several companies takes its theme from the input. Any field can be missing:

```rust
use serde::Deserialize;
use uxpdf::prelude::*;

#[derive(Deserialize)]
struct Input {
    #[serde(default)]
    theme: Theme, // {"theme": {"accent": "#5F3DC4", "font_size": 10, "table": "grid"}}
}

#[pdf(theme = input.theme.clone())]
fn Invoice(input: Json<Input>) {
    uxpdf! { "…" }
}
```

A field of the type `Color` takes `"#5F3DC4"` or a name of the theme, such as `"accent"`.

## Fonts

Roboto is built in, with Latin, Greek and Cyrillic letters in four styles. Every `.ttf` and `.otf` works:

```rust,no_run
use uxpdf::prelude::*;

fn inter() -> Font {
    let read = |file: &str| std::fs::read(file).expect("the font is there");
    Font::new(read("Inter-Regular.ttf"))
        .and_then(|font| font.bold(read("Inter-Bold.ttf")))
        .and_then(|font| font.italic(read("Inter-Italic.ttf")))
        .expect("these are fonts")
}

#[pdf(theme = Theme::default().font(inter()))]
fn Letter() {
    uxpdf! { "Hello" }
}
```

`Font::new(include_bytes!("Inter-Regular.ttf"))` puts the font into the program instead. That is what a [command](command.md)
and [WebAssembly](wasm.md) need, since they have no files beside them.

- `font.fallback(other)` is for letters that the font does not have, such as Chinese or Japanese ones in a name.
- A document contains only the letters it uses. An `.otf` goes in as a whole, which can make the file large.
- A letter that no font has shows an empty box, and there is a warning with its name.
- Read a font once and keep it, for example in a `LazyLock`, if you make many documents.
