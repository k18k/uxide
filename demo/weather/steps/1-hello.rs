use uxide::prelude::*;

#[component]
fn App() -> impl IntoView {
    let count = signal(0);
    set_theme(Theme::new().color(Color::Accent, 0x0F766E, 0x5EEAD4));

    ux! {
        Stack {
            title: "Hello from Rust",
            View {
                padding: 24,
                gap: 16,
                Text { font_size: 28, bold: true, "Count: {count}" }
                Text { color: Color::SecondaryText, "One codebase, three native apps." }
                Button { on_click: move || count.update(|n| *n += 1), "Add one" }
            }
        }
    }
}

#[uxide::main(ios, android, web)]
fn main() {
    uxide::launch(App);
}

#[cfg(test)]
mod tests {
    use uxide::headless::Headless;

    use super::App;

    #[test]
    fn the_button_counts() {
        let app = Headless::mount(App);
        app.click("Add one");
        assert_eq!(app.texts()[0], "Count: 1");
    }
}
