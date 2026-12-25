use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    ux! { View { padding: 24, Text { "Hello" } } }
}

#[uxide::main]
fn main() {
    uxide::launch(App);
}
