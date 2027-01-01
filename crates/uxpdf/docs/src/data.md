# Data

The parameter of a function with `#[pdf]` says what the document takes:

| Parameter | Input |
|---|---|
| `input: Json<Input>` | JSON, for a type with `#[derive(Uxv)]` of [uxv](https://docs.rs/uxv) |
| `input: String`, `input: Vec<u8>` | The text or the bytes as they are |
| none | Nothing |

```rust
use uxpdf::prelude::*;
use uxv::Uxv;

#[derive(Uxv)]
struct Input {
    name: String,
    /// It can be missing.
    note: Option<String>,
    /// It can be missing too, and is an empty list then.
    #[uxv(default)]
    items: Vec<Item>,
}

#[derive(Uxv)]
struct Item {
    name: String,
    price: f64,
}

#[pdf(title = format!("For {}", input.name))]
fn Offer(input: Json<Input>) {
    let total: f64 = input.items.iter().map(|item| item.price).sum();
    uxpdf! {
        "For {input.name}: {total:.2}"
        if let Some(note) = &input.note { "{note}" }
    }
}
```

The options of `#[pdf(…)]` can use the input, as `title` does here.

Data that does not fit is an error, and no half document. It says everything that is wrong, each with its place:

```text
error: cannot read the input: items[0].price is missing, notes is not known here
```

A key that the struct does not have is a mistake too, since it is often a slip. `#[uxv(loose)]` on the struct leaves such keys out. A field can have rules, such as `#[uxv(min = 1)]` for a text that must not be empty: see [what uxv knows](https://docs.rs/uxv).

## Another format

Implement `FromInput` for a type of your own:

```rust
use uxpdf::{Error, FromInput, prelude::*};

struct Csv(Vec<Vec<String>>);

impl FromInput for Csv {
    fn from_input(input: Vec<u8>) -> Result<Self, Error> {
        let text = String::from_utf8(input).map_err(|_| Error::Input("it is not text".into()))?;
        Ok(Csv(text.lines().map(|line| line.split(';').map(str::to_string).collect()).collect()))
    }
}

#[pdf]
fn Rows(input: Csv) {
    uxpdf! {
        Table { for row in &input.0 { TableRow { for cell in row { "{cell}" } } } }
    }
}
```
