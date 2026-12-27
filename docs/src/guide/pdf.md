# PDF documents

This page shows how an app or its server makes a PDF: a receipt to share, a ticket, a monthly report. That is the work of [uxpdf](https://k18k.github.io/uxide/uxpdf/), a crate of its own from the same repository. It needs no browser and no other program, and it works on phones, on servers and in browsers.

![An invoice, a report with a chart and a résumé, made with uxpdf](../images/uxpdf-templates.jpg)

[Try it in the browser](https://k18k.github.io/uxide/uxpdf/playground/): change the code on the left, and the page on the right follows.

## In the app

```bash
cargo add uxpdf --no-default-features
```

Put each document into a file of its own, since uxpdf has a `Text`, a `Color` and others with the same names as Uxide:

```rust,ignore (needs the crate uxpdf)
// receipt.rs
use uxpdf::prelude::*;

#[derive(Clone)]
pub struct Order {
    pub number: u32,
    pub items: Vec<(String, f64)>,
}

/// A document is written like a component, with elements for paper.
#[pdf]
pub fn Receipt(order: Order) {
    let total: f64 = order.items.iter().map(|(_, price)| price).sum();
    uxpdf! {
        Heading { "Receipt {order.number}" }
        Table { columns: [Column::share(1), Column::fit().end()],
            TableHead { "What" "Price" }
            for (name, price) in &order.items {
                TableRow { "{name}" { Numbers::ENGLISH.show(*price, 2) } }
            }
            TableRow { bold: true, "Total" { Numbers::ENGLISH.show(total, 2) } }
        }
    }
}
```

`bytes()` is the finished file. `share_file` opens the share dialog of the system with it, and `save_file` lets the user choose a place:

```rust,ignore (needs the crate uxpdf)
// lib.rs
use uxide::prelude::*;

mod receipt;
use receipt::{Order, Receipt};

#[component]
fn Share(order: Order) -> impl IntoView {
    ux! {
        Button {
            on_click: move || match Receipt(order.clone()).bytes() {
                Ok(file) => share_file("receipt.pdf", "application/pdf", file),
                Err(error) => alert("No receipt", &error.to_string()),
            },
            "Share the receipt"
        }
    }
}
```

- An invoice takes one or two milliseconds on a laptop. Make a document of hundreds of pages in the [background](async.md#long-computations).
- To show it before sharing, `svg()` gives each page as a picture.
- It adds about 0.9 MB to a web app, with gzip, mostly its fonts. If that is too much, let the server make the documents.

## On a server

An [endpoint](server.md) can answer with `Bytes`, and the app shares what it gets:

```rust,ignore (needs the crate uxpdf)
#[endpoint(GET, "/orders/{id}/receipt")]
pub fn receipt(id: u32) -> Bytes;

// The server:
.on(receipt::serve_in(&signed_in, async |session, id| Ok(Receipt(session.order(id).await?).bytes()?.into())))

// The app:
let file = receipt(7).await?;
share_file("receipt.pdf", "application/pdf", file);
```

## What else it can do

Tables that repeat their heading on every page, page numbers, a list of contents, themes, charts, QR codes, passwords, archives (PDF/A) and electronic invoices. There are [templates](https://k18k.github.io/uxide/uxpdf/templates.html) for an invoice, a report, a letter, a ticket, a certificate and a résumé. It does not read HTML or change files that exist: the page [Compared with others](https://k18k.github.io/uxide/uxpdf/compared.html) says when another tool is the better choice.
