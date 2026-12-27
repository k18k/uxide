# uxpdf

Write PDF documents as components in Rust, and build them into a command or a WebAssembly module that takes JSON.

```rust
use serde::Deserialize;
use uxpdf::prelude::*;

#[derive(Deserialize)]
struct Input {
    month: String,
    days: Vec<Day>,
}

#[derive(Deserialize)]
struct Day {
    name: String,
    total: f64,
}

#[component]
fn Item(day: &Day) {
    uxpdf! {
        Row { padding_y: 6, justify: Justify::SpaceBetween,
            "{day.name}"
            Text { bold: day.total >= 1000.0, "{day.total:.2}" }
        }
        Rule {}
    }
}

#[pdf(name = monthly_report, title = format!("Report for {}", input.month))]
fn MonthlyReport(input: Json<Input>) {
    uxpdf! {
        EachPage(page, total) {
            Text { place: Place::BottomRight, font_size: 9, "page {page} / {total}" }
        }
        Text { font_size: 26, bold: true, "{input.month}" }
        for day in &input.days {
            Item { day }
        }
    }
}

uxpdf::generators!(MonthlyReport);
```

Content flows over as many pages as it needs. No browser and no other program is involved: the crate lays the pages out
and writes the file itself.

## Start

uxpdf is not on crates.io yet. Until then the command comes from the repository:

```bash
cargo install --git https://github.com/k18k/uxide uxpdf
uxpdf new shop-documents
```

and the dependency in `Cargo.toml` too: `uxpdf = { git = "https://github.com/k18k/uxide" }`. Then
`cargo run -- input.json` in the project makes the first PDF.

## Where the data comes from

The parameter of a function with `#[pdf]` says what it takes:

| Parameter | Input |
|---|---|
| `input: Json<Input>` | JSON, for a type with `#[derive(Deserialize)]` |
| `input: Yaml<Input>` | YAML, with the feature `yaml`, which needs Rust 1.89 |
| `input: String`, `input: Vec<u8>` | The text or the bytes as they are |
| none | Nothing |

For another format, implement `FromInput` for a type of your own. Data that does not fit is an error with the place:
`JSON: missing field \`month\` at line 1 column 11`.

### A command

`uxpdf build cli` puts one program into `dist`, with the fonts and pictures in it. It takes a file, a text or the output
of another command:

```bash
shop-documents input.json                                # writes monthly_report.pdf
shop-documents --data '{"month": "May", "days": []}' -o may.pdf
curl -s https://example.com/may.json | shop-documents > may.pdf
```

A program with several documents, `generators!(MonthlyReport, Invoice)`, takes the name of one first:
`shop-documents invoice input.json`.

### WebAssembly and JavaScript

`uxpdf build wasm` puts `shop-documents.wasm`, a JavaScript file with a function for each document and its types for
TypeScript into `dist`. An object becomes JSON; a string and bytes are passed as they are:

```js
import { monthly_report } from "./dist/shop-documents.js";

const pdf = await monthly_report({ month: "May", days: [] }); // a Uint8Array
```

It works in browsers and in Node. Where files are loaded in a special way, as in Cloudflare Workers, give the module to
`init` first: `await init(module)`. An input that does not fit rejects the promise with the message.

### In a program of your own

```rust,no_run
use uxpdf::prelude::*;

#[pdf(size = PageSize::A5, margin = 32)]
fn Ticket(name: String) {
    uxpdf! { Text { font_size: 20, "Ticket for {name}" } }
}

fn main() -> Result<(), uxpdf::Error> {
    Ticket("Ada".into()).save("ticket.pdf")?; // or .bytes()
    Ok(())
}
```

Without the command and the formats: `uxpdf = { …, default-features = false }` has no dependency besides its macros.

## Elements

Lengths are points: 72 are an inch, 28.35 a centimeter.

| Element | What it is | Properties of its own |
|---|---|---|
| `View { … }` | Elements below each other | `gap`, `align`, `justify` |
| `Row { … }` | Elements beside each other | `gap`, `align`, `justify` |
| `Text { "…" }`, or only `"…"` | Text that breaks into lines | `font_size`, `line_height`, `bold`, `italic`, `color`, `align`, `font` |
| `Image { data: … }` | A JPEG or PNG: `include_bytes!("logo.png")` or what `std::fs::read` gave | |
| `Rule {}` | A line across | |
| `PageBreak {}` | What follows begins on a new page | |
| `EachPage(page, total) { … }` | Stands on every page, behind the content | `inset`, the distance to the edge: 24 without it |

All but the last two have `width`, `height`, `grow`, `padding` (also `padding_x`, `padding_top` and so on), `background`,
`border`, `border_color`, `corner_radius`, `link`, `offset_x`, `offset_y`, `place` and `keep_together`.

- `place: Place::BottomRight` takes an element out of the flow and puts it into a corner, to a side or into the middle of
  the element around it. In `EachPage` that is the page.
- `keep_together: true` moves an element to the next page as a whole if it does not fit. A `Row` and an `Image` always do
  that.
- `grow: 1` shares the free width of a `Row`, or the free height of a `View` with a `height`.

Texts show names and fields: `"{day.name}: {day.total:.2}"`. `if`, `if let`, `match` and `for` stand between elements, and
`{ expression }` shows another view, a text, an `Option` or a `Vec`. A component with a parameter `children: Children` can
hold elements.

The options of `#[pdf(…)]` are `name`, `size`, `landscape`, `margin`, `font`, `font_size`, `color`, `title`, `author` and
`language`. They can use the input.

## Fonts

Roboto is built in, with Latin, Greek and Cyrillic letters. Any other TrueType font works:

```rust,no_run
use uxpdf::prelude::*;

fn inter() -> Font {
    let read = |file: &str| std::fs::read(file).expect("the font is there");
    Font::new(read("Inter-Regular.ttf")).and_then(|font| font.bold(read("Inter-Bold.ttf"))).expect("it is a font")
}

#[pdf(font = inter())]
fn Letter() {
    uxpdf! { "Hello" }
}
```

A file contains only the letters it uses, and its text can be searched and copied. A letter that the font lacks shows an
empty box; the command prints a warning, and `render()` lists them.

## Tests

`render()` gives the pages without a file to open:

```rust
use uxpdf::prelude::*;

let pages = Pdf::new("two", uxpdf! { "first" PageBreak {} "second" }).render().unwrap();
assert_eq!(pages.pages(), 2);
assert_eq!(pages.lines(2), ["second"]);
```

## What is missing

- Kerning and ligatures, and scripts that need more than one glyph after the other, such as Arabic or Hindi. Text that
  runs from right to left.
- Fonts with PostScript outlines (`.otf`), and interlaced PNG files.
- Table headings that repeat on every page, vector drawings, forms, and PDF/A.

uxpdf is made beside [Uxide](https://github.com/k18k/uxide), a framework for apps with native views, and does not need it.
The license is MIT or Apache 2.0; Roboto is under Apache 2.0.
