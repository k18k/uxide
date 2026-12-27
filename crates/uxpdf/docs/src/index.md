# uxpdf

PDF documents as components, in Rust. You describe a page the way you describe a user interface, and uxpdf lays it out,
breaks it into pages and writes the file. No browser, no LaTeX and no other program is involved.

<a class="try" href="playground/">Try it in the browser</a>

```rust,ignore
#[pdf(name = invoice, theme = Theme::new(Color::hex(0x0B7285)))]
fn Invoice(input: Json<Input>) {
    uxpdf! {
        EachPage(page, total) {
            Text { place: Place::BottomRight, font_size: 8, "Page {page} of {total}" }
        }
        Heading { "Invoice {input.number}" }
        Table { columns: [Column::share(1), Column::fit().end()],
            TableHead { "Description" "Amount" }
            for item in &input.items {
                TableRow { "{item.name}" { Numbers::ENGLISH.show(item.price, 2) } }
            }
        }
    }
}
```

{{template invoice}}

- **From data to a file.** A document takes JSON, YAML or anything else, and the types of Rust check it.
- **Three ways to run it.** As a function in a Rust program, as [one command](command.md) without anything to install, or
  as [WebAssembly](wasm.md) in browsers and in Node.
- **Made for real documents.** Tables repeat their headings, headings stay with their text, pages know their number, and a
  list of contents fills itself.
- **Fast and small.** An invoice takes one or two milliseconds on a laptop. A command with fonts and everything is 2 to 3 MB.
- **Ready for rules.** Tagged for screen readers, PDF/A for archives, PDF/UA, and electronic invoices.

[Start here](start.md), or look at the [templates](templates.md). The [Rust API](https://docs.rs/uxpdf) is on docs.rs.
