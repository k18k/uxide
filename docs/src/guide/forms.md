# Forms

This page shows how a form comes from a struct: its fields, lists that grow, their rules, what is said about mistakes, and how the data gets to a server. Since 0.11.

The struct takes `#[derive(Uxv)]` of [uxv](https://docs.rs/uxv), a small crate without dependencies:

```bash
cargo add uxv
```

```rust
use uxide::prelude::*;
use uxv::Uxv;

#[derive(Uxv)]
struct SignUp {
    #[uxv(email, label = "E-mail")]
    email: String,
    #[uxv(password, min = 8)]
    password: String,
    #[uxv(min = 18)]
    age: Option<u8>,
}

#[component]
fn Join() -> impl IntoView {
    let form = form::<SignUp>();
    let join = move |data: SignUp| alert("Welcome", &data.email);
    ux! { Form { form: form, on_submit: join, "Join" } }
}

let app = uxide::headless::Headless::mount(Join);
app.type_text("E-mail", "ada@example.com");
app.type_text("Password", "secret");
app.click("Join");
assert!(app.texts().contains(&"Use at least 8 characters".to_string()));
```

`on_submit` gets the struct, and only when nothing is wrong with it. A server that reads the same struct with uxv checks the same rules.

## What the form does by itself

- **A mistake shows once the user has left its field**, and goes with the key that puts it right. Passing through an empty field is no mistake.
- **The button can always be pressed.** If something is wrong, each field says what, and the cursor goes to the first one. A list or a checkbox has no cursor, so its mistake stands at the button too.
- **The return key goes to the next text field** on the screen, and sends the form from the last one. The number keyboard of an iPhone has no such key, so a button above it does the same.
- **A field without a value is `None`** if it is an `Option`. An empty text is a text: say `min = 1` where that is not enough.
- **Numbers are read as people write them**, `1 234,5` too. The field keeps what was typed.

| In the struct | In the form |
|---|---|
| `String` | A text field, with several lines if `max` is over 200 |
| `#[uxv(email)]`, `#[uxv(url)]` | With the keyboard for it, and without corrections |
| `#[uxv(password)]` | Hidden, and filled in by the system. With two of them it offers a new password |
| Numbers | With the keyboard for numbers |
| `bool` | A `Checkbox` |
| An enum without data | A `Select` |
| `#[uxv(date)]` | A text field for `2027-01-31` |
| A struct inside | Its fields, under its label. Behind an `Option` it is `None` while nobody has written into it |
| `Vec<…>` | [A list](#lists) with buttons to add an item and to take one away |
| Anything else, such as a map or an enum with data | [An element of yours](#an-element-of-yours) |

The label is the name of the field, `first_name` as "First name", or what `label` says.

## A layout of your own

Put a `Field` where each should be. `SignUp::EMAIL` is there for every field of the struct, so a slip does not compile.

```rust
use uxide::prelude::*;
use uxv::Uxv;

#[derive(Uxv)]
struct Address {
    #[uxv(min = 1)]
    street: String,
    zip: Option<String>,
    #[uxv(min = 1)]
    city: String,
}

#[component]
fn Delivery() -> impl IntoView {
    let form = form::<Address>();
    ux! {
        Form {
            form: form,
            on_submit: |address: Address| alert("Saved", &address.city),
            Field { of: Address::STREET, placeholder: "Main Street 12" }
            Row {
                gap: 12,
                Field { of: Address::ZIP, label: "Postcode", width: 120 }
                Field { of: Address::CITY, grow: 1 }
            }
            "Save"
        }
    }
}
# let app = uxide::headless::Headless::mount(Delivery);
# assert!(app.type_text("Postcode", "30-001"));
```

A `Field` finds its form by the struct, also in a component below. Only for two forms of the same struct on one screen, say which: `Field { form: second, of: Address::CITY }`. A field that is not on the screen keeps its value.

Into a struct inside go with `then`: `Field { of: Order::ADDRESS.then(Address::CITY) }`. `form.get`, `form.set`, `form.check` and `form.fail` take the same.

## Lists

A list needs nothing of its own. For a layout of your own, go through `form.items` with a loop:

```rust
use uxide::prelude::*;
use uxv::Uxv;

#[derive(Uxv)]
struct Order {
    #[uxv(min = 1)]
    lines: Vec<Line>,
}

#[derive(Uxv)]
struct Line {
    #[uxv(min = 1)]
    product: String,
    #[uxv(min = 1)]
    count: u32,
}

#[component]
fn Cart() -> impl IntoView {
    let form = form::<Order>();
    ux! {
        Form {
            form: form,
            on_submit: |order: Order| alert("Ordered", &order.lines.len().to_string()),
            for line in form.items(Order::LINES) {
                key: line,
                Row {
                    gap: 12,
                    Field { of: line.then(Line::PRODUCT), grow: 1 }
                    Field { of: line.then(Line::COUNT), width: 80 }
                    Button { on_click: move || line.remove(), "Remove" }
                }
            }
            Button { on_click: move || form.add(Order::LINES), "Add a product" }
            "Order"
        }
    }
}
# let app = uxide::headless::Headless::mount(Cart);
# app.click("Add a product");
# app.type_text("Product", "Tea");
# app.type_text("Count", "2");
# app.click("Order");
# assert_eq!(app.dialogs(), ["Ordered: 1"]);
```

- **`line` is the item and not its number.** Take out the one in the middle, and the others keep what is in them, and their mistakes.
- **`line.then(Line::COUNT)` works wherever a field does**: `form.fail(line.then(Line::COUNT), "Only 3 are left")`.
- `form.add` puts the cursor into the new item. To fill it: `form.set(form.items(Order::LINES)[0].then(Line::COUNT), 1)`.
- In a list of texts or numbers, the item is the field: `Field { of: tag }`.
- For a component of yours that shows one item, the type is `FormItem<Order, Line>`.

## An element of yours

An element inside a `Field` takes the place of the usual one, and keeps the label and the mistake. It takes part with `form.get` and `form.set`:

```rust
use uxide::prelude::*;
use uxv::Uxv;

#[derive(Uxv)]
struct Review {
    #[uxv(min = 1, max = 5)]
    stars: u8,
}

#[component]
fn Rate() -> impl IntoView {
    let form = form::<Review>();
    ux! {
        Form {
            form: form,
            on_submit: |review: Review| alert("Thank you", &review.stars.to_string()),
            Field {
                of: Review::STARS,
                label: "How was it?",
                Row {
                    for stars in 1..=5_u8 {
                        Button { on_click: move || form.set(Review::STARS, stars), "{stars}" }
                    }
                }
            }
            "Send"
        }
    }
}
# let app = uxide::headless::Headless::mount(Rate);
# app.click("4");
# app.click("Send");
```

## In steps

`form.check` looks only at the fields of this step, and shows what is wrong with them:

```rust
# use uxide::prelude::*;
# use uxv::Uxv;
# #[derive(Uxv)]
# struct SignUp { #[uxv(email)] email: String, #[uxv(min = 1)] name: String }
#[component]
fn Steps() -> impl IntoView {
    let form = form::<SignUp>();
    let step = signal(1);
    let next = move || {
        if form.check(SignUp::EMAIL) {
            step.set(2);
        }
    };
    ux! {
        Form {
            form: form,
            on_submit: |data: SignUp| alert("Welcome", &data.name),
            if step.get() == 1 {
                Field { of: SignUp::EMAIL }
                Button { on_click: next, "Next" }
            } else {
                Field { of: SignUp::NAME }
                Button { on_click: move || form.submit(), "Join" }
            }
        }
    }
}
# let app = uxide::headless::Headless::mount(Steps);
# app.type_text("Email", "ada@example.com");
# app.click("Next");
# assert!(app.type_text("Name", "Ada"));
```

## With a server

A procedure of [a server in Rust](server.md) goes into `on_submit` by itself:

```rust
# mod api {
#     use uxide::rpc;
#     use uxv::Uxv;
#     #[rpc::root]
#     #[derive(Clone)]
#     pub struct App;
#     #[derive(Uxv)]
#     pub struct Order { #[uxv(min = 1)] pub product: String, #[uxv(server = is_in_stock)] pub count: u32 }
#     #[derive(Uxv)]
#     pub struct Placed { pub id: u32 }
#     #[rpc::server]
#     async fn is_in_stock(count: &u32, _app: &App) -> Result<(), String> {
#         if *count <= 3 { Ok(()) } else { Err("Only 3 are left".into()) }
#     }
#     #[rpc::mutation]
#     pub async fn place(_app: App, order: Order) -> rpc::Result<Placed> { let _ = order; Ok(Placed { id: 7 }) }
#     rpc::router! { place }
# }
# use api::Order;
use uxide::prelude::*;

#[component]
fn Checkout() -> impl IntoView {
    let form = form::<Order>();
    ux! {
        Form {
            form: form,
            on_submit: api::place,
            on_done: |placed| alert("Thank you", &format!("Order {}", placed.id)),
            "Order"
        }
    }
}
# let app = uxide::headless::Headless::mount(Checkout);
# app.type_text("Product", "Tea");
# app.type_text("Count", "9");
# app.click("Order");
# app.answer_from(&api::router(api::App));
# assert!(app.texts().contains(&"Only 3 are left".to_string()));
# app.type_text("Count", "2");
# app.click("Order");
# app.answer_from(&api::router(api::App));
# assert_eq!(app.dialogs(), ["Thank you: Order 7"]);
```

- **The button is off while the data is on its way**, and the return key waits too. For a button of your own: `disabled: form.is_running()`.
- **What the server refuses stands at its field**, also deep in a list: the rules of the struct, and [those that ask the server](server.md). If the user has changed the field in the meantime, it says nothing about the old value.
- **Everything else stands at the button**: no connection, a `Refusal`, or the procedure's own error.
- **`on_done` gets the answer.** It runs also if the user has left the screen by then.
- **More arguments, or a header?** Return the call: `on_submit: move |order| api::shop::place(shop_id, order)`.

With any other server, `on_submit` is a closure that returns nothing, and these help:

| | |
|---|---|
| `form.fill(data)` | Puts in what the server has. What the user has changed already stays; a list counts as one field |
| `form.fail(SignUp::EMAIL, "This address has an account")` | A mistake that only the server can know. It goes when the field changes |
| `form.fail_all("No connection")` | One that belongs to no field. It goes with the next try |
| `form.refuse(&errors)` | The `Errors` of uxv from the server, each at its field |
| `form.is_changed()` | Whether the user has changed something, to ask before they leave |
| `form.value()` | What is in it now, or what is wrong. Reactive |

Switch the button off while the data is on its way: `disabled: move || join.pending()` with a [`mutation`](data.md).

## In other words

Uxide says mistakes in English. For your language, or for a rule of your own, call `set_form_words` once when the app starts:

```rust
use uxide::prelude::*;

set_form_words(|issue| {
    let limit = issue.limit.as_deref().unwrap_or_default();
    Some(match &*issue.code {
        "required" => "To pole jest wymagane".into(),
        "minLength" if limit != "1" => format!("Co najmniej {limit} znaków"),
        // The name of the function in `#[uxv(rule = accepted)]`.
        "accepted" => "Bez zgody nie możemy założyć konta".into(),
        _ => return None,
    })
});
```

`None` leaves it to Uxide. `add` and `remove` are the buttons of a list, and `issue.path` says of which one. The codes of mistakes are in [the documentation of uxv](https://docs.rs/uxv/latest/uxv/struct.Issue.html). For labels in several languages write `label: t!("email")` at the `Field`.

## Not there yet

- Items of a list that the user puts into another order.
- Rules that ask a server while the user types. They run with the button.
- A calendar for dates. Put a button with [`pick_date`](dates.md) into the `Field`.
