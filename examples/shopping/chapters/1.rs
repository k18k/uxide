use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    ux! {
        Stack {
            title: "Shopping",
            View {
                padding: 16,
                gap: 12,
                Text { font_size: 22, bold: true, "Nothing to buy" }
                Text { color: Color::SecondaryText, "Your list is empty." }
            }
        }
    }
}

#[uxide::main(ios, android, web, gtk, windows, mac)]
fn main() {
    uxide::launch(App);
}

#[uxide::tests]
mod tests {
    use uxide::testing::Driver;

    async fn an_empty_list_says_so(app: Driver) {
        app.see("Nothing to buy").await;
    }
}
