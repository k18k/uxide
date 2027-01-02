//! The app that is measured against the one in `../expo`. A change here needs
//! the same change there.

use uxide::prelude::*;

const ROWS: usize = 1_000;
const PICTURES: usize = 40;
const STRIP: u32 = 0x0F766E;

const FIRST: [&str; 20] = [
    "Ada",
    "Alan",
    "Barbara",
    "Carl",
    "Donald",
    "Edsger",
    "Frances",
    "Grace",
    "Hedy",
    "Ivan",
    "Joan",
    "Katherine",
    "Linus",
    "Margaret",
    "Niklaus",
    "Olga",
    "Peter",
    "Radia",
    "Shafi",
    "Tim",
];
const LAST: [&str; 25] = [
    "Allen", "Baker", "Clark", "Dijkstra", "Evans", "Fisher", "Garcia", "Hopper", "Ito", "Johnson", "Kowalska",
    "Lopez", "Meyer", "Novak", "Olsen", "Perlman", "Quinn", "Rossi", "Santos", "Turing", "Ueda", "Vogel", "Wirth",
    "Young", "Zhang",
];
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

#[derive(Clone, PartialEq)]
struct Person {
    name: String,
    order: String,
    amount: String,
    picture: String,
}

fn people() -> Vec<Person> {
    let person = |index: usize| Person {
        name: format!("{} {}", FIRST[index % FIRST.len()], LAST[index * 7 % LAST.len()]),
        order: format!("Order {}", index + 1),
        amount: format!("${}.{:02}", 5 + index * 37 % 495, index * 13 % 100),
        picture: asset(&format!("people/{}.png", index % PICTURES)),
    };
    (0..ROWS).map(person).collect()
}

#[component]
fn People() -> impl IntoView {
    let people = stored(people());
    // When the first picture was on screen, for measure.py.
    let ready = signal(String::new());
    let loaded = move || {
        if ready.with_untracked(String::is_empty) {
            spawn(async move {
                next_frame().await;
                ready.set(format!("Ready at {:.0}", timestamp()));
            });
        }
    };

    ux! {
        View {
            grow: 1,
            View {
                padding: 16,
                gap: 4,
                background: Color::hex(STRIP),
                Text { font_size: 22, bold: true, color: Color::hex(0xFFFFFF), "1,000 orders" }
                Text { font_size: 12, color: Color::hex(0xFFFFFF), text: ready }
            }
            List {
                grow: 1,
                row_padding: 0,
                separators: false,
                count: move || people.with(Vec::len),
                row: move |index: Signal<usize>| ux! {
                    Row {
                        height: 72,
                        padding_x: 16,
                        gap: 12,
                        align: Align::Center,
                        Image {
                            source: move || people.with(|all| all[index.get()].picture.clone()),
                            width: 48,
                            height: 48,
                            corner_radius: 24,
                            on_load: loaded,
                        }
                        View {
                            grow: 1,
                            gap: 2,
                            Text {
                                font_size: 16,
                                bold: true,
                                max_lines: 1,
                                text: move || people.with(|all| all[index.get()].name.clone()),
                            }
                            Text {
                                font_size: 14,
                                color: Color::SecondaryText,
                                text: move || people.with(|all| all[index.get()].order.clone()),
                            }
                        }
                        Text { font_size: 16, text: move || people.with(|all| all[index.get()].amount.clone()) }
                    }
                },
            }
        }
    }
}

#[component]
fn Fields() -> impl IntoView {
    let (name, email, note) = (signal(String::new()), signal(String::new()), signal(String::new()));
    let news = signal(false);
    let saved = signal(String::new());
    let is_empty = move || name.with(String::is_empty) || !email.with(|email| email.contains('@'));

    ux! {
        ScrollView {
            grow: 1,
            padding: 16,
            gap: 16,
            Text { font_size: 22, bold: true, "New order" }
            TextInput { value: name, placeholder: "Name", content: ContentType::Name }
            TextInput { value: email, placeholder: "Email", keyboard: Keyboard::Email, content: ContentType::Email }
            TextInput { value: note, placeholder: "Note" }
            Row {
                align: Align::Center,
                Text { grow: 1, font_size: 16, "Send me news" }
                Switch { value: news, label: "Send me news" }
            }
            Button {
                disabled: is_empty,
                on_click: move || saved.set(format!("Saved for {}", name.get())),
                "Save"
            }
            Text { color: Color::SecondaryText, text: saved }
        }
    }
}

/// What was sold on each of 60 days.
fn sales() -> Vec<f64> {
    (0..60).map(|day| 40.0 + (day * 17 % 23) as f64 + day as f64 * 0.8).collect()
}

fn line_chart(size: Size) -> Vec<Shape> {
    let sales = sales();
    let step = size.width / (sales.len() - 1) as f64;
    let points: Vec<(f64, f64)> =
        sales.iter().enumerate().map(|(day, sold)| (day as f64 * step, size.height * (1.0 - sold / 120.0))).collect();
    let mut under = points.clone();
    under.extend([(size.width, size.height), (0.0, size.height)]);
    let grid = (0..5).map(|line| {
        let y = size.height * line as f64 / 4.0;
        Shape::line([(0.0, y), (size.width, y)], 1, Color::hex(0xD4D4D4))
    });
    grid.chain([Shape::area(under, Color::hex(STRIP)).opacity(0.2), Shape::line(points, 2, Color::hex(STRIP))])
        .collect()
}

fn bar_chart(size: Size) -> Vec<Shape> {
    let slot = size.width / MONTHS.len() as f64;
    let mut shapes = Vec::new();
    for (index, month) in MONTHS.into_iter().enumerate() {
        let height = (size.height - 20.0) * (30 + index * 29 % 70) as f64 / 100.0;
        let x = index as f64 * slot;
        shapes.push(
            Shape::bar(x + 3.0, size.height - 20.0 - height, slot - 6.0, height)
                .corner_radius(4)
                .fill(Color::hex(STRIP)),
        );
        let name = Shape::text(month, x + slot / 2.0, size.height - 4.0).align(Align::Center);
        shapes.push(name.font_size(11).fill(Color::hex(0x737373)));
    }
    shapes
}

#[component]
fn Chart() -> impl IntoView {
    ux! {
        ScrollView {
            grow: 1,
            padding: 16,
            gap: 16,
            Text { font_size: 22, bold: true, "Sold each day" }
            Canvas { height: 200, label: "Sold each day, rising", shapes: line_chart }
            Text { font_size: 22, bold: true, "Sold each month" }
            Canvas { height: 200, label: "Sold each month", shapes: bar_chart }
        }
    }
}

#[component]
fn App() -> impl IntoView {
    // Expo's app is light too: dark mode is not what is compared.
    set_theme_mode(Mode::Light);
    let tab = signal(0_usize);
    ux! {
        Tabs {
            selected: tab,
            Tab { title: "Orders", icon: icons::USER, People {} }
            Tab { title: "Form", icon: icons::EDIT, Fields {} }
            Tab { title: "Chart", icon: icons::HEART, Chart {} }
        }
    }
}

#[uxide::main(ios, android)]
fn main() {
    uxide::launch(App);
}

#[cfg(test)]
mod tests {
    use uxide::headless::Headless;

    use super::*;

    #[test]
    fn the_list_has_a_thousand_orders() {
        let app = Headless::mount(App);
        assert_eq!(app.list_counts(), [1_000]);
        let last = &people()[999];
        assert_eq!((last.name.as_str(), last.order.as_str()), ("Tim Santos", "Order 1000"));
        assert_eq!((last.amount.as_str(), last.picture.as_str()), ("$338.87", "asset:people/39.png"));
    }

    #[test]
    fn the_form_can_be_saved_once_it_is_filled_in() {
        let app = Headless::mount(App);
        app.select_tab("Form");
        assert_eq!(app.is_disabled("Save"), Some(true));
        app.type_text("Name", "Ada");
        app.type_text("Email", "ada@example.com");
        app.click("Save");
        assert!(app.texts().contains(&"Saved for Ada".to_string()));
    }

    #[test]
    fn the_charts_have_a_shape_for_every_value() {
        let app = Headless::mount(App);
        app.select_tab("Chart");
        assert_eq!(app.shapes("Sold each day, rising").len(), 7);
        assert_eq!(app.shapes("Sold each month").len(), 24);
    }
}
