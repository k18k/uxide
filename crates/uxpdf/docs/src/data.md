# Data

The parameter of a function with `#[pdf]` says what the document takes:

| Parameter | Input |
|---|---|
| `input: Json<Input>` | JSON, for a type with `#[derive(Deserialize)]` |
| `input: Yaml<Input>` | YAML, with the feature `yaml`, which needs Rust 1.89 |
| `input: String`, `input: Vec<u8>` | The text or the bytes as they are |
| none | Nothing |

```rust
use serde::Deserialize;
use uxpdf::prelude::*;

#[derive(Deserialize)]
struct Input {
    name: String,
    /// It can be missing.
    note: Option<String>,
    /// It can be missing too, and is an empty list then.
    #[serde(default)]
    items: Vec<Item>,
}

#[derive(Deserialize)]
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

Data that does not fit is an error with the place, and no half document:

```text
error: cannot read the input: JSON: missing field `price` at line 1 column 52
```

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
