# Changelog

## 0.2.0 (2027-01-02)

- **`json!`** writes any JSON as it looks: `json!({ "name": name, "tags": ["a", null] })`, with data of your types in it.
- `json["tags"][1]` reads any JSON, and compares: `json["age"] == 36`. What is not there is `null`. `data.to_value()` makes `Json` of data.
- **Rules that read the whole**, from anywhere inside of it: a rule takes `&Order` after its value, and `#[uxv(in = Order)]` says what the struct is a part of. In anything else it does not compile. `in = Page<T>`, `in = for<T> Page<T>` and `in = for<W: Shop> W` are for generic wholes, and for several that have something in common.
- A struct with `in = …` can be checked alone as well, without the rules that read its whole.
- **Rules that know where they are**: `&Place` has the index in every list around the value.
- **Rules of a struct**: `#[uxv(rule = a_function)]` above it.
- A rule can return an `Issue` with a code of its own, also one that points at an item of its list.
- `Issue` has a `text`, for a rule that has something to say to people: `Issue::new("sold_out", None).text("Only 3 are left")`.
- `#[uxv(server = a_function)]`, for a framework with a server: see [Uxide](https://docs.uxide.dev/guide/server.html#rules-that-ask-the-server).
- A rule takes `&str` for a `String`, and `&Option<T>` to run for `None` too.
- A rule can name up to five other fields, and take `&str`, `&[Line]` and `&u32` for them beside each other.
- `#[derive(Uxv)]` gives each field a name that the compiler knows, `SignUp::EMAIL`, and ways such as `Order::ITEMS.item(1).then(Item::COUNT)`. Forms of Uxide use them. A constant of yours with the same name needs another one.
- To change: **a rule waits until the fields that it names are right**, `same_as` too. One mistake is one error now. Two rules that wait for each other do not compile; put them into one above the struct.
- To change: a type with an `impl Uxv` of your own needs `uxv::plain!(Color);`, and a function that reads any data takes `T: uxv::Data` in place of `T: Uxv`.
- `#[uxv(rename_all_fields = "camelCase")]` renames the fields in the variants of an enum, as with serde.
- A list that needs at least one item says "is empty", as a text does.

## 0.1.0 (2027-01-01)

The first version: `#[derive(Uxv)]` reads JSON, checks it, writes it and describes it as JSON Schema.
