# In a Rust program

```bash
cargo add uxpdf
cargo add serde --features derive
```

A function with `#[pdf]` returns a `Pdf`:

```rust,no_run
use uxpdf::prelude::*;

#[pdf(size = PageSize::A5)]
fn Ticket(name: String) {
    uxpdf! { Heading { "Ticket for {name}" } }
}

fn main() -> Result<(), uxpdf::Error> {
    let pdf = Ticket("Ada".into());
    pdf.save("ticket.pdf")?;
    let bytes: Vec<u8> = pdf.bytes()?; // for the answer of a server
    println!("{} bytes", bytes.len());
    Ok(())
}
```

Without the attribute, `Pdf::new("name", view)` does the same, and the options are its methods.

## On a server

Making a document is work for the processor and not waiting, and takes one or two milliseconds for an invoice. In an asynchronous
server, run long documents where blocking is allowed, such as `tokio::task::spawn_blocking`.

```rust,ignore
async fn invoice(Path(id): Path<u64>) -> impl IntoResponse {
    let pdf = Invoice(load(id).await).bytes().unwrap();
    ([(CONTENT_TYPE, "application/pdf")], pdf)
}
```

The same input always gives the same bytes, so a hash of them is good for a cache.

## Tests

`render()` gives the lines of each page, without a file to open:

```rust
use uxpdf::prelude::*;

let pages = Pdf::new("two", uxpdf! { "first" PageBreak {} "second" }).render().unwrap();
assert_eq!(pages.pages(), 2);
assert_eq!(pages.lines(2), ["second"]);
assert!(pages.warnings().is_empty());
```

`svg()` gives each page as an SVG, to compare with a saved one or to show in a web page.

## Errors and warnings

An `Error` means that there is no file: the data does not fit, a picture is damaged, or an option contradicts another one.
Warnings are for what will not look right, such as a letter that no font has. Look at them in your tests.

## Without the rest

`uxpdf = { version = "0.1", default-features = false }` leaves the command and JSON out. Then it has no dependency besides its
macros.
