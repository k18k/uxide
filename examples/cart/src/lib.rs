//! One app in English, Polish and Arabic: texts from files, plural forms,
//! amounts and dates of the user's region, and a layout that turns around.

use uxide::prelude::*;

const DELIVERY: Date = Date { year: 2026, month: 12, day: 28 };

#[component]
fn Good(name: String, price: f64, count: Signal<u32>) -> impl IntoView {
    let price = format::currency(price, "EUR");
    ux! {
        Row {
            padding: 16,
            gap: 12,
            align: Align::Center,
            background: Color::Surface,
            corner_radius: 16,
            View { grow: 1, Text { bold: true, "{name}" } Text { color: Color::SecondaryText, "{price}" } }
            Text { "{count}" }
            Button { on_click: move || count.update(|count| *count += 1), "+" }
        }
    }
}

#[component]
fn App() -> impl IntoView {
    let (bread, olives, tea) = (signal(0), signal(0), signal(0));
    let (name, ordered) = (signal(String::new()), signal(false));
    let count = memo(move || bread.get() + olives.get() + tea.get());
    let total = memo(move || {
        let amount = f64::from(bread.get()) * 3.2 + f64::from(olives.get()) * 4.75 + f64::from(tea.get()) * 1250.0;
        format::currency(amount, "EUR")
    });

    ux! {
        Stack {
            title: t!("title"),
            ScrollView {
                padding: 16,
                gap: 12,
                Good { name: t!("goods.bread"), price: 3.2, count: bread }
                Good { name: t!("goods.olives"), price: 4.75, count: olives }
                Good { name: t!("goods.tea"), price: 1250.0, count: tea }
                Text { t!("cart.items", count: count.get()) }
                Text { font_size: 22, bold: true, t!("cart.total", amount: total.get()) }
                Text { color: Color::SecondaryText, t!("deliver", day: format::date_as(DELIVERY, DateStyle::Full)) }
                TextInput { value: name, placeholder: t!("name") }
                Button { on_click: move || ordered.set(true), t!("order") }
                if ordered.get() { Text { t!("thanks", name: name.get()) } }
            }
        }
    }
}

#[uxide::main(ios, android, web, gtk, windows, mac)]
fn main() {
    uxide::launch(App);
}

#[cfg(test)]
mod tests {
    use uxide::headless::Headless;

    use super::App;

    /// What the app says about the number of things, after this many taps.
    fn counted(locale: &str, taps: usize) -> String {
        uxide::set_languages(&["en", "pl", "ar"]);
        let app = Headless::mount_in(locale, App);
        (0..taps).for_each(|_| assert!(app.click("+")));
        app.texts()[9].clone()
    }

    #[test]
    fn every_language_has_its_own_plural_forms() {
        assert_eq!(counted("en-GB", 1), "1 thing in your cart");
        assert_eq!([1, 2, 5].map(|taps| counted("pl-PL", taps))[1..], ["2 rzeczy w koszyku", "5 rzeczy w koszyku"]);
        assert_eq!([0, 2].map(|taps| counted("ar-EG", taps)), ["سلتك فارغة", "منتجان في سلتك"]);
        // A language it does not have.
        assert_eq!(counted("fr-FR", 0), "0 things in your cart");
    }
}
