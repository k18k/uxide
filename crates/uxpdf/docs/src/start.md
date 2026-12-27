# Start

You need [Rust](https://rustup.rs), version 1.88 or newer. Install the command, make a project and run it:

```bash
cargo install uxpdf
uxpdf new my-invoice --template invoice
cd my-invoice
cargo run -- input.json
```

That writes `invoice.pdf`. The project has two files that matter: `src/main.rs` with the document, and `input.json` with
its data. Change one of them and run it again.

The [templates](templates.md) are `invoice`, `monthly_report`, `letter`, `ticket`, `certificate` and `resume`.

## What is in a document

```rust
use serde::Deserialize;
use uxpdf::prelude::*;

/// The data. Fields that are missing in the JSON are an error with their name.
#[derive(Deserialize)]
struct Input {
    title: String,
    points: Vec<String>,
}

/// A part that can be used many times.
#[component]
fn Note(text: &str) {
    uxpdf! { View { padding: 10, background: Color::SURFACE, "{text}" } }
}

/// The document. Its name is the name of the file.
#[pdf(name = notes, title = input.title.clone())]
fn Notes(input: Json<Input>) {
    uxpdf! {
        Heading { "{input.title}" }
        for point in &input.points {
            Note { text: point }
        }
    }
}

// The `main` function of the program.
uxpdf::generators!(Notes);
```

- **Elements** begin with a capital letter: `View { … }`. In the braces stand their properties, `padding: 10,`, and what is in
  them.
- **Texts** stand in quotes and show names and fields in braces: `"{item.name}: {item.price:.2}"`.
- `if`, `if let`, `match` and `for` work as in Rust, without anything special.
- `{ expression }` puts in a text, a view, an `Option` or a `Vec` that Rust made.
- **Components** are functions with `#[component]`. Their parameters are their properties, and one called `children` takes what
  stands in their braces.

Lengths are in points: 72 are an inch, 28.35 a centimeter. A4 is 595 points wide and 842 high.
