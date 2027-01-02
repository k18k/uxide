use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    let name = signal(String::new());
    let guests = signal(2.0);
    let news = signal(false);
    let ready = memo(move || !name.get().trim().is_empty());

    ux! {
        Stack {
            title: "Book a table",
            ScrollView {
                padding: 24,
                gap: 20,
                TextInput { value: name, placeholder: "Your name", content: ContentType::Name }
                View {
                    gap: 8,
                    Text { "{guests} guests" }
                    Slider { label: "Guests", value: guests, min: 1, max: 12, step: 1 }
                }
                Checkbox { value: news, "Send me the menu" }
                Button {
                    disabled: move || !ready.get(),
                    on_click: move || {
                        alert(
                            "Booked",
                            &format!("{}, a table for {}", name.get(), guests.get()),
                        )
                    },
                    "Book"
                }
            }
        }
    }
}

#[uxide::main(ios, android, web)]
fn main() {
    uxide::launch(App);
}
