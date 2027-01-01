# Changelog

## Unreleased

- `#[derive(Uxv)]` gives each field a name that the compiler knows: `SignUp::EMAIL`. Forms of Uxide use it. A constant of yours with the same name needs another one.
- A list that needs at least one item says "is empty", as a text does.

## 0.1.0 (2027-01-01)

The first version: `#[derive(Uxv)]` reads JSON, checks it, writes it and describes it as JSON Schema.
