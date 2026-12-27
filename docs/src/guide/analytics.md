# Which screens are used

This page shows how to tell an analytics service which screens people use. Since 0.2.

`on_screen` tells about every screen that the user sees: the first one, a pushed one, another tab, a sheet, and the screen below when one of them has closed. Uxide sends nothing by itself and prefers no service. Hand the name to the one you use, with a [`Request`](data.md).

This is all it takes for [PostHog](https://posthog.com/docs/api/capture), and others differ in the address and the names of the fields:

```rust
use uxide::prelude::*;

/// A number for this installation, made up on the first start.
fn visitor() -> String {
    storage::get("visitor").unwrap_or_else(|| {
        let visitor = format!("{:.0}", timestamp());
        storage::set("visitor", &visitor);
        visitor
    })
}

fn track(event: &str, screen: &str) {
    let body = serde_json::json!({
        "api_key": "phc_…",
        "distinct_id": visitor(),
        "event": event,
        "properties": { "$screen_name": screen },
    });
    // Without a connection the event is lost, and the user notices nothing.
    Request::post("https://eu.i.posthog.com/i/v0/e/").json(&body).send(|_| {});
}

#[component]
fn App() -> impl IntoView {
    on_screen(|screen| track("$screen", screen.name()));
    ux! {
        Stack {
            title: "Orders",
            Button { on_click: || track("order started", "Orders"), "New order" }
        }
    }
}
# let app = uxide::headless::Headless::mount(App);
# assert_eq!(app.pending_requests().len(), 1);
```

Call `on_screen` in the root component, before `ux!`. Headers from `http::set_header` go only to the server of `http::set_base_url`. If your app has no base address, they go everywhere, so set the token on the requests to your own server instead.

| | For `/orders/7?from=ad` | For a screen without an address |
|---|---|---|
| `screen.route()` | `/orders/{id}` | empty |
| `screen.path()` | `/orders/7` | empty |
| `screen.title()` | what the title bar or the tab said when it opened | the same; often empty for a sheet |
| `screen.name()` | the route | the title |
| `screen.is_sheet()` | whether it is a sheet | |
| `screen.is_return()` | whether the user came back to it from a screen that closed | |

Prefer the route, or `name()`: it is one name for all orders, and it has nothing in it that belongs to a user. `path()` and a title may.

Something that is not a screen, such as a tap on "Pay", is a call to your own `track` in its handler. To count only visits in front of the user, see [`app_active`](files.md#in-front-or-in-the-background).

## App Tracking Transparency

Apple's question "Allow this app to track your activity across other companies' apps and websites?" is for one purpose: connecting what somebody does in your app with data of **other** companies, for advertising, or handing it to a data broker. Counting the screens of your own app is not that, as long as the service you use does not combine it with data of others. Then ask nothing.

If your app does that, for example with an advertising SDK, ask before it starts:

```rust
use uxide::prelude::*;

fn start_ads(with_tracking: bool) {}

fn after_welcome() {
    Permission::Tracking.ask(|allowed| start_ads(allowed));
}
# uxide::headless::Headless::mount(|| { after_welcome(); "" });
```

```toml
[ios.info]
NSUserTrackingUsageDescription = "Shows you fewer ads that do not interest you."
```

iOS asks once. After a no, the app must work as before. Android and browsers do not have this question and answer yes, which only means that the system does not mind: the laws on consent, such as those of the EU, hold on every platform, and for your own analytics too.
