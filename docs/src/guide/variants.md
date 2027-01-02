# Several builds of one app

This page shows how to make several builds of one app, such as one for testers and one for the stores. Since 0.2.

They can be on the same phone, each with its own name, icon and server. `uxide.toml` describes the app and, for each *variant*, only what is different:

```toml
[app]
name = "Orders"
id = "com.example.orders"
icon = "assets/icon.png"

[values]
server = "https://api.example.com"
page_size = 50

[variant.staging]
id = "com.example.orders.staging"
name = "Orders (staging)"
icon = "assets/icon-staging.png"
values = { server = "https://staging.example.com" }
```

```bash
uxide run ios --variant staging
uxide build android --bundle --variant staging
uxide submit android --variant staging
```

`run`, `build`, `submit`, `test`, `check`, `open` and `symbolicate` take `--variant`. Without it they mean the app as `[app]` describes it. The environment variable `UXIDE_VARIANT` does the same, also for `cargo test`.

## Values for the code

`app_value!` reads `[values]` while the app is compiled:

```rust,ignore (app_value! reads the uxide.toml of an app)
use uxide::prelude::*;

#[component]
fn App(server: String, page_size: u32) -> impl IntoView {
    http::set_base_url(&server);
    ux! { Text { "{page_size} orders on a page" } }
}

#[uxide::main(ios, android, web)]
fn main() {
    let server: &str = app_value!("server");
    let page_size: u32 = app_value!("page_size");
    uxide::launch(move || ux! { App { server: server, page_size: page_size } });
}
```

A text is a `&'static str`, and numbers and `true` are what they look like. A name that is not in `uxide.toml` is an error of the compiler, and so is one that only some variants have. The values are a part of the app, where everybody can read them: no passwords, no secret keys.

`app_info().variant` is the name of the variant, or `None`. It is for a mark in a corner; prefer a value over an `if` on the name.

For a value of your own computer that nobody else needs, there is [`uxide run --env`](../reference/commands.md#values-for-development).

## What a variant can change

Directly under `[variant.staging]` stand the keys of `[app]`, and `values`. The other sections are below it, with only what is different:

```toml
[variant.staging.splash]
background = "#fff4e0"

[variant.staging.android.signing]
keystore = "staging.jks"
alias = "staging"
```

An `id` of a variant is for every platform, also if `[ios]` or `[android]` has one of its own. Give it a `scheme` of its own too if the app has one: two apps on a phone cannot both open the same links. Each variant is an app of its own for the stores, for push messages and for the data on the phone.

Every command reads all variants, so a mistake in one is found long before its release.

## From a tag

The workflow of [`uxide ci github`](ci.md) builds the variant that a tag asks for: `v1.2.0` is the app itself, `v1.2.0-staging` the variant `staging`. For a branch, start the workflow by hand on GitHub and type the name of the variant.
