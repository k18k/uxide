use uxide::prelude::*;

const SALES: [f64; 7] = [32.0, 48.0, 41.0, 76.0, 64.0, 92.0, 118.0];

#[component]
fn App() -> impl IntoView {
    let chosen = signal(None::<usize>);

    ux! {
        Stack {
            title: "Sales",
            View {
                padding: 24,
                gap: 16,
                Text {
                    font_size: 28,
                    bold: true,
                    text: move || match chosen.get() {
                        Some(day) => format!("Day {}: {}", day + 1, SALES[day]),
                        None => format!("Total: {}", SALES.iter().sum::<f64>()),
                    },
                }
                Canvas {
                    height: 160,
                    label: "Sales of a week, rising",
                    shapes: move |size: Size| {
                        let step = size.width / SALES.len() as f64;
                        SALES
                            .iter()
                            .enumerate()
                            .map(|(day, sold)| {
                                let bar = Shape::bar(
                                    day as f64 * step + 4.0,
                                    size.height - sold,
                                    step - 8.0,
                                    *sold,
                                );
                                bar.corner_radius(6).opacity(
                                    if chosen.get().is_none_or(|it| it == day) {
                                        1.0
                                    } else {
                                        0.3
                                    },
                                )
                            })
                            .collect()
                    },
                    on_hold: move |place: Option<Point>| {
                        chosen.set(
                            place.map(|Point { x, .. }| ((x / 48.0) as usize).min(SALES.len() - 1)),
                        )
                    },
                }
                Text { color: Color::SecondaryText, "Hold a bar and move." }
            }
        }
    }
}

#[uxide::main(ios, android, web)]
fn main() {
    uxide::launch(App);
}
