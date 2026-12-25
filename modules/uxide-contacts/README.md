# uxide-contacts

Lets the user choose somebody from the contacts of the phone, for [Uxide](https://github.com/k18k/uxide) apps on iOS and Android.

```rust
use uxide::prelude::*;
use uxide_contacts::Contacts;

#[component]
fn Invite() -> impl IntoView {
    let number = signal(String::new());
    ux! {
        View {
            TextInput { value: number, placeholder: "Phone number" }
            Button {
                on_click: move || Contacts::pick_phone().or(|| None).then(move |picked| {
                    if let Some(picked) = picked {
                        number.set(picked.value);
                    }
                }),
                "Choose from contacts"
            }
        }
    }
}
```

- `Contacts::pick_phone()` and `Contacts::pick_email()` open the system's list. The answer has the `name` and the `value`, or is `None` if the user closed the list.
- **No permission is needed.** The app sees only what the user has chosen, so the stores do not ask why it reads the contacts. It cannot read all of them.
- Browsers have no contacts. In an app for the web too the compiler asks for a fallback, like `.or(|| None)` above.
