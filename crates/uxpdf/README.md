# uxpdf

PDF documents as components, in Rust: invoices, reports, tickets and letters, from JSON or any other data.

**[Documentation](https://k18k.github.io/uxide/uxpdf/)** · **[Try it in the browser](https://k18k.github.io/uxide/uxpdf/playground/)** ·
[Templates](https://k18k.github.io/uxide/uxpdf/templates.html)

<img src="https://raw.githubusercontent.com/k18k/uxide/main/docs/src/images/uxpdf-templates.jpg" alt="An invoice, a report with a chart and a résumé, made with uxpdf">

```rust
use serde::Deserialize;
use uxpdf::prelude::*;

#[derive(Deserialize)]
struct Input {
    number: String,
    items: Vec<Item>,
}

#[derive(Deserialize)]
struct Item {
    name: String,
    price: f64,
}

#[pdf(name = invoice, theme = Theme::new(Color::hex(0x0B7285)), title = format!("Invoice {}", input.number))]
fn Invoice(input: Json<Input>) {
    let total: f64 = input.items.iter().map(|item| item.price).sum();
    uxpdf! {
        EachPage(page, total_pages) {
            Text { place: Place::BottomRight, font_size: 8, "Page {page} of {total_pages}" }
        }
        Heading { "Invoice {input.number}" }
        Table { columns: [Column::share(1), Column::fit().end()],
            TableHead { "Description" "Amount" }
            for item in &input.items {
                TableRow { "{item.name}" { Numbers::ENGLISH.show(item.price, 2) } }
            }
            TableRow { bold: true, "Total" { Numbers::ENGLISH.show(total, 2) } }
        }
    }
}

uxpdf::generators!(Invoice);
```

No browser, no LaTeX and no other program is involved: the crate lays the pages out and writes the file itself.

## Start

```bash
cargo install uxpdf
uxpdf new my-invoice --template invoice
cd my-invoice && cargo run -- input.json
```

- `uxpdf build cli` makes one program that takes the data from a file, an argument or another command.
- `uxpdf build wasm` makes a WebAssembly module with a JavaScript function for each document, for browsers and Node.
- In a Rust program, `Invoice(data).bytes()?` is the file.

## What it has

Tables with repeated headings and cells over columns and rows, styles in texts, lists, columns, page numbers, a list of
contents, links and bookmarks. Themes for a whole document. JPEG, PNG and SVG, QR codes, bar codes and simple charts. Fonts
of your own with kerning, and fallbacks for letters they lack. Passwords with AES-256, tagged files for screen readers,
PDF/A-3b, PDF/UA-1, attached files and electronic invoices, and fields to fill in.

It does not have HTML, changing files that exist, scripts such as Arabic, Hebrew and Hindi, signatures and footnotes. The
documentation [compares it with others](https://k18k.github.io/uxide/uxpdf/compared.html).

## How it is tested

Files from its tests pass [veraPDF](https://verapdf.org) for PDF/A-3b and PDF/UA-1, and are read by qpdf, pdf.js and Apple's
PDFKit. Tens of thousands of random documents and damaged pictures and fonts go through it without a panic.

Rust 1.88 is enough; the feature `yaml` needs 1.89. Without default features there is no dependency besides its macros. The
command needs the feature `json`, which is on.

uxpdf is made beside [Uxide](https://github.com/k18k/uxide), a framework for apps with native views, and does not need it. The
license is MIT or Apache 2.0; Roboto, the font in it, is under Apache 2.0.
