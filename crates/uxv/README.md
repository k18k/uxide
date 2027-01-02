# uxv

One struct says what your data looks like. From it come reading and writing JSON, the rules, and a JSON Schema.

```rust
use uxv::Uxv;

#[derive(Uxv)]
struct SignUp {
    #[uxv(email)]
    email: String,
    #[uxv(min = 8)]
    password: String,
    #[uxv(same_as = password)]
    again: String,
    #[uxv(min = 18)]
    age: Option<u8>,
    #[uxv(rule = accepted)]
    terms: bool,
}

fn accepted(terms: &bool) -> bool {
    *terms
}

let text = r#"{ "email": "ada@gmail", "password": "secret", "again": "secret", "terms": true, "debug": 1 }"#;
let errors = SignUp::from_json(text).err().unwrap();
assert_eq!(
    errors.to_string(),
    "email is not of the form email, password has fewer than 8 characters, debug is not known here"
);
```

- **Reading checks.** There is no second step that somebody forgets.
- **Every mistake at once**, each with its place and a code, so that you can say it in any language.
- **Strict.** A key that the struct does not have is a mistake, unless the struct says `loose`.
- **No libraries of others**, not even for the macro. It takes a moment to compile.

It is made by the people of [Uxide](https://uxide.dev/), and needs nothing of it.

## Reading and writing

```rust
use uxv::Uxv;

#[derive(Debug, PartialEq, Uxv)]
struct Point {
    x: i32,
    y: Option<i32>,
}

let point = Point::from_json(r#"{ "x": 1 }"#)?;
assert_eq!(point, Point { x: 1, y: None });
assert_eq!(point.to_json(), r#"{"x":1}"#);
assert_eq!(vec![1, 2].to_json(), "[1,2]");
# Ok::<(), uxv::Errors>(())
```

| Function | What it does |
|---|---|
| `T::from_json(text)` | Reads and checks. `Err` has [everything that is wrong](#mistakes) |
| `T::from_value(json)` | The same for a `Json`, which may come from another format |
| `value.to_json()` | Writes it |
| `value.check()` | Runs the rules for a value that your program has made itself |
| `T::json_schema()` | What it looks like, for other programs |

It works for numbers, `bool`, `char`, `String`, `Cow<'static, str>`, `Option`, `Box`, `Rc`, `Arc`, `Vec`, arrays, tuples, sets and maps, and for your structs and enums. `Json` is any JSON, for data whose shape you do not know.

- **A missing field and `null`** are both `None`, and `None` is not written. To tell them apart use `Option<Option<T>>`: missing is `None`, and `null` is `Some(None)`.
- **Nothing is converted.** `"400"` is no number and `1.0` no whole one.
- **Numbers keep every digit**, also those of `u128` and `f64`. Infinity and NaN are written as `null`, since JSON does not have them.
- **An empty text is a text.** A field that must not be empty says `min = 1`.

**What strangers send cannot bring your program down by its depth.** Lists and objects may lie in each other 128 levels deep, and what goes deeper is a mistake like any other. A struct can contain itself, in a `Vec` or a `Box`.

## Rules

| Attribute | The value |
|---|---|
| `min = 1`, `max = 80` | has at least or at most so many characters or items, or is a number in between |
| `email` | is an address with a dot in its domain: `ada@gmail` is nearly always a slip |
| `url` | is a whole one, with `http://` or `https://` |
| `uuid`, `date`, `date_time` | looks like `123e4567-…`, `2024-02-29`, `2024-02-29T10:00:00Z` |
| `same_as = password` | is the same as another field |
| `rule = a_function` | makes your function say `true` |
| `each(min = 1, max = 20)` | is a list whose every item follows these rules |

They hold for what is in an `Option` too, and say nothing about `None`. There are no regular expressions: write a function.

## Rules of your own

A rule is a function. It says what it needs, in this order, and leaves out the rest:

| Argument | What it is |
|---|---|
| `postcode: &str` | The value of the field. As `&Option<String>` the rule runs for `None` too |
| `country: &str` | Other fields beside it, up to five, named in `rule = fits(country)` |
| `order: &Order` | [The whole](#the-whole) that the struct is in |
| `place: &Place` | Where it is: `place.index()` in the list around it, and `place.indexes()` in all of them |

It returns `bool`, or `Result<(), Issue>` with a code of its own.

**A rule waits for the fields that it names.** It runs as soon as they are right, also while others are wrong. So a wrong country is one mistake, and not also a wrong postcode:

```rust
use uxv::Uxv;

#[derive(Uxv)]
struct Trip {
    title: String,
    from: u32,
    #[uxv(rule = later(from))]
    to: u32,
}

fn later(to: &u32, from: &u32) -> bool {
    to > from
}

let errors = Trip::from_json(r#"{ "from": 5, "to": 4 }"#).err().unwrap();
assert_eq!(errors.to_string(), "title is missing, to is refused by the rule `later`");
```

Two rules that wait for each other do not compile. Put them into one, above the struct: `#[uxv(rule = a_function)]` gets all of it, once its fields are right.

### The whole

A rule deep inside can read all of the data. `in = Order` says what a struct is a part of:

```rust
use uxv::{Place, Uxv};

#[derive(Uxv)]
struct Order {
    products: Vec<u32>,
    customers: Vec<Customer>,
}

#[derive(Uxv)]
#[uxv(in = Order)]
struct Customer {
    lines: Vec<Line>,
}

#[derive(Uxv)]
#[uxv(in = Order)]
struct Line {
    #[uxv(rule = is_there, rule = not_twice_in_a_row)]
    product: u32,
}

fn is_there(product: &u32, order: &Order) -> bool {
    order.products.contains(product)
}

fn not_twice_in_a_row(product: &u32, order: &Order, place: &Place) -> bool {
    let [customer, line] = place.indexes()[..] else { return false };
    line == 0 || order.customers[customer].lines[line - 1].product != *product
}

let text = r#"{ "products": [1, 2], "customers": [{ "lines": [] }, { "lines": [{ "product": 1 }, { "product": 1 }, { "product": 3 }] }] }"#;
let errors = Order::from_json(text).err().unwrap();
assert_eq!(
    errors.to_string(),
    "customers[1].lines[1].product is refused by the rule `not_twice_in_a_row`, \
     customers[1].lines[2].product is refused by the rule `is_there`"
);
```

- **The path comes by itself**, with the place in every list.
- **In anything else it does not compile**: "`Line` cannot stand in `Invoice`". Everything between the two needs `in = Order` as well. A struct without it is a whole of its own, and stands anywhere.
- **Alone it can be checked too.** `Line::from_json(…)` and `line.check()` run everything but the rules that read the order, since there is none. So can a `Vec<Line>`.
- **It runs once all of the data could be read**, and only where the value itself is right.
- **A rule for a whole list can point at one item**: `Err(place.item(2).then(Line::PRODUCT).issue("twice"))`.

**Generic wholes** work as well. `in = Page<T>` is for a struct with a `T` of its own, and `in = for<T> Page<T>` for one without. So a struct can also be a part of several wholes that have something in common:

```rust
use uxv::Uxv;

trait Shop {
    fn products(&self) -> &[u32];
}

#[derive(Uxv)]
#[uxv(in = for<W: Shop> W)]
struct Line {
    #[uxv(rule = is_there::<W>)]
    product: u32,
}

fn is_there<W: Shop>(product: &u32, whole: &W) -> bool {
    whole.products().contains(product)
}

#[derive(Uxv)]
struct Order { products: Vec<u32>, lines: Vec<Line> }

impl Shop for Order {
    fn products(&self) -> &[u32] {
        &self.products
    }
}

let errors = Order::from_json(r#"{ "products": [1], "lines": [{ "product": 2 }] }"#).err().unwrap();
assert_eq!(errors.to_string(), "lines[0].product is refused by the rule `is_there`");
```

With `for`, the functions in `rule = …` of this struct run only once all of the data could be read.

### Names and ways

`#[derive(Uxv)]` gives each field a constant, `Order::CUSTOMERS`, and from there a way into the data that the compiler checks: `Order::CUSTOMERS.item(1).then(Customer::LINES).item(0)`.

A type with an `impl Uxv` of your own needs one line more, so that it can stand in others: `uxv::plain!(Color);`. A function that reads any data takes `T: uxv::Data`.

For a large example, see [an invoice by the European standard](https://github.com/k18k/uxide/blob/main/crates/uxv/tests/invoice.rs) with some forty of its rules.

## Names and defaults

| On a field | |
|---|---|
| `rename = "type"` | Its name in JSON, [if that is not yours to choose](#json-of-others) |
| `alias = "kind"` | One more that is read |
| `default`, `default = 5` | What it is when it is missing |
| `null` | Writes `null` for `None` |
| `skip` | Is not in JSON. It gets its default |
| `flatten` | The fields of this struct, or the entries of this map, stand among the others |
| `text` | A type of another library that is a text in JSON, by its `Display` and `FromStr`: dates, addresses |
| `with = a_module` | Any other, with `read`, `write` and `schema` in that module |
| `label = "E-mail"` | Its `title` in the schema |
| `password` | Its format in the schema |

| On a struct or an enum | |
|---|---|
| `loose` | Keys that it does not have are left out, for answers of servers that are not yours: they get new fields at any time |
| `rename_all = "camelCase"` | Also `snake_case`, `kebab-case`, `PascalCase`, `SCREAMING_SNAKE_CASE`, `lowercase`, `UPPERCASE`. On a struct it is about the fields, on an enum about the variants. For [JSON of others](#json-of-others) |
| `rename_all_fields = "camelCase"` | On an enum: the same for the fields in its variants |
| `default` | Missing fields come from `Default` of the struct |

### JSON of others

`rename`, `rename_all` and `rename_all_fields` are for JSON that somebody else has designed: the API of another company, a file format, a server that is not in Rust. There, `last_digits` may have to be `lastDigits`.

Where both sides are yours and use the same struct, leave them out. The names fit by themselves, and there is one name less to keep in mind for each field.

```rust
use uxv::Uxv;

/// As another company sends it.
#[derive(Debug, PartialEq, Uxv)]
#[uxv(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum Payment {
    BankTransfer { account_holder: String },
    Card { last_digits: String },
}

let payment = Payment::from_json(r#"{ "type": "bankTransfer", "accountHolder": "Ada" }"#)?;
assert_eq!(payment, Payment::BankTransfer { account_holder: "Ada".into() });
# Ok::<(), uxv::Errors>(())
```

## Enums

```rust
use uxv::Uxv;

#[derive(Debug, PartialEq, Uxv)]
enum State {
    New,
    Sent { to: String },
}

assert_eq!(State::from_json(r#""New""#)?, State::New);
assert_eq!(State::Sent { to: "Ada".into() }.to_json(), r#"{"Sent":{"to":"Ada"}}"#);

#[derive(Debug, PartialEq, Uxv)]
#[uxv(tag = "kind")]
enum Event {
    Opened,
    Paid { amount: u32 },
    /// Whatever a newer server sends.
    #[uxv(other)]
    Unknown,
}

assert_eq!(Event::from_json(r#"{ "kind": "Paid", "amount": 3 }"#)?, Event::Paid { amount: 3 });
assert_eq!(Event::from_json(r#"{ "kind": "Refunded", "why": "broken" }"#)?, Event::Unknown);
# Ok::<(), uxv::Errors>(())
```

With `#[uxv(untagged)]` nothing says which variant it is. The first one that fits is taken, and if none does, you see what the closest one lacks. Prefer a tag: it is faster, and its mistakes are clearer. Variants take `rename` and `alias` too.

## Mistakes

`Errors` is a list of `Issue`, each with a `path`, a `code` and sometimes a `limit`. `message()` is a sentence in English. For other languages look at the code:

```rust
use uxv::{Issue, Uxv};

#[derive(Uxv)]
struct User {
    #[uxv(min = 3)]
    name: String,
}

fn in_polish(issue: &Issue) -> String {
    let limit = issue.limit.as_deref().unwrap_or_default();
    match &*issue.code {
        "required" => "To pole jest wymagane".into(),
        "minLength" => format!("Co najmniej {limit} znaki"),
        _ => "Coś się nie zgadza".into(),
    }
}

let errors = User::from_json(r#"{ "name": "A" }"#).err().unwrap();
let words: Vec<String> = errors.of("name").map(in_polish).collect();
assert_eq!(words, ["Co najmniej 3 znaki"]);
```

`Errors` is JSON as well, so a server can answer with it, and the app knows which field each belongs to. After 100 mistakes no more are collected.

## Beside serde

serde reads many formats, and nearly every library has its types ready for it. uxv is for JSON, and puts the rules into the same place as the fields. Both can stand on one struct.

Its tests read and write random data with both, which has to be the same. On an M-series Mac, with a program made to be small, reading structs takes about twice as long as with `serde_json`, since uxv looks at everything before it gives up: some 300 MB in a second. Writing is as fast.

## License

[MIT](https://github.com/k18k/uxide/blob/main/LICENSE-MIT) or [Apache 2.0](https://github.com/k18k/uxide/blob/main/LICENSE-APACHE), as you like.
