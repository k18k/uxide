# uxide-location

Where the user is, for [Uxide](https://github.com/k18k/uxide) apps on iOS, Android and the web.

```rust
use uxide::prelude::*;
use uxide_location::{Accuracy, Location};

#[component]
fn Here() -> impl IntoView {
    let text = signal(String::new());
    ux! {
        View {
            Button {
                on_click: async move || match Location::current(Accuracy::Block).await {
                    Ok(place) => text.set(format!("{:.3}, {:.3}", place.latitude, place.longitude)),
                    Err(error) => text.set(error),
                },
                "Where am I?"
            }
            Text { text: text }
        }
    }
}
```

- `Location::current(accuracy)` answers once. It asks for the permission by itself; without it, or without a signal, it fails with a reason.
- `Location::follow(accuracy).each(|place| …)` runs for every new place while the screen is shown.
- `place.distance_to(&other)` is in meters.

The system shows the user why the app asks. Write that in `uxide.toml`:

```toml
[ios.info]
NSLocationWhenInUseUsageDescription = "Sorts the shops by distance."
```

An app that never asks for `Accuracy::Exact` still lists the exact location in its Android manifest.

It does not work while the app is in the background.
