# Changes of uxpdf

uxpdf has a version of its own, apart from Uxide. Before 1.0, a new minor version (0.x) may change the API.

## 0.2.0 (2027-01-02)

- **Data is read by [uxv](https://crates.io/crates/uxv) and not by serde.** A wrong input now says everything that is wrong, and a field can have rules. To change: `cargo add uxv`, `use uxv::Uxv`, `#[derive(Uxv)]` in place of `#[derive(Deserialize)]`, and `#[uxv(…)]` in place of `#[serde(…)]`. A key that the struct does not have is a mistake now: `#[uxv(loose)]` on the struct leaves it out as before.
- **YAML is gone**, with `Yaml<T>` and the feature `yaml`. To go on with it, write a `FromInput` of your own with a library for YAML. The feature `json` is gone too: JSON is always there.
- `Color::parse` and data take a tint of a color of the theme: `accent 0.1`.

## 0.1.1 (2026-12-27)

- The page on crates.io shows what the documents look like. The code is the same as in 0.1.0.

## 0.1.0 (2026-12-27)

- The first version.
