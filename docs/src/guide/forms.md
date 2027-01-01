# Forms

This page shows how a form comes from a struct: its fields, their keyboards, their rules and what is said about mistakes. Since 0.11.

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
- **The return key goes to the next text field**, and sends the form from the last one. The number keyboard of an iPhone has no such key.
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
| Anything else | [An element of yours](#an-element-of-yours) |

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
        if form.check([SignUp::EMAIL]) {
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

| | |
|---|---|
| `form.fill(data)` | Puts in what the server has. What the user has changed already stays |
| `form.fail(SignUp::EMAIL, "This address has an account")` | A mistake that only the server can know. It goes when the field changes |
| `form.fail_all("No connection")` | One that belongs to no field. It goes with the next try |
| `form.refuse(&errors)` | The `Errors` of uxv from the server, each at its field |
| `form.is_changed()` | Whether the user has changed something, to ask before they leave |
| `form.value()` | What is in it now, or what is wrong. Reactive |

While the data is on its way, switch the button off: `disabled: move || join.pending()` with a [`mutation`](data.md), and `disabled: join.is_running()` with one of [a server in Rust](server.md).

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

`None` leaves it to Uxide. The codes are in [the documentation of uxv](https://docs.rs/uxv/latest/uxv/struct.Issue.html). For labels in several languages write `label: t!("email")` at the `Field`.

## Not there yet

- Lists of fields that grow, such as the lines of an invoice: show them with elements of your own.
- Rules that ask a server while the user types. Check in `on_submit`, and use `form.fail`.
- A calendar for dates. Put a button with [`pick_date`](dates.md) into the `Field`.
