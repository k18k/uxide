//! What one only looks at.

use uxide::prelude::*;

use crate::checks::Card;
use crate::{About, Device};

pub const ROWS: &[&str] = &[
    "`View`, `Row`, `ScrollView`, `Layers`",
    "`Text`",
    "`spans`: parts with looks of their own",
    "`on_click` of a `Span`: links in a text",
    "`selectable` with a \"…\" after several lines",
    "`Icon`",
    "`Image`",
    "Moving pictures: APNG",
    "`Canvas`",
    "`Spinner`",
    "`Split`",
    "`reduced_motion`",
    "`set_theme`, dark mode",
    "`Native`",
    "`#[native_module]` of your own",
];

const LONG: &str = "A text that is longer than two lines on every phone, and that one can select to copy it. What does not fit is cut, and three dots say so. Nobody sees this sentence, unless the window is very wide.";

#[component]
pub fn Looks() -> impl IntoView {
    let (moved, tapped) = (signal(false), signal(0));
    let (split, steps) = (signal(140.0), signal(2.0));
    let dark = signal(theme_mode());
    effect(move || set_theme_mode(dark.get()));
    let about = use_context::<About>();
    ux! {
        Card {
            row: ROWS[0],
            how: "Three boxes beside each other, the last one as wide as there is room. A dot lies on its corner. Tap them: they glide.",
            Row {
                gap: 8,
                height: 56,
                on_click: move || moved.update(|moved| *moved = !*moved),
                label: "Boxes",
                View {
                    width: 56,
                    corner_radius: 10,
                    background: Color::Accent,
                    animate: 300,
                    rotate: move || if moved.get() { 90 } else { 0 },
                }
                View {
                    width: 56,
                    corner_radius: 28,
                    background: Color::Success,
                    animate: 300,
                    offset_y: move || if moved.get() { 8 } else { 0 },
                }
                Layers {
                    grow: 1,
                    View { corner_radius: 10, background: Gradient::horizontal([Color::Accent, Color::Danger]) }
                    View {
                        align: Align::End,
                        padding: 6,
                        View { width: 12, height: 12, corner_radius: 6, background: Color::Warning, shadow: true }
                    }
                }
            }
        }
        Card {
            row: ROWS[1],
            how: "Large, bold, in the middle, and cut after one line. It grows with the size of text that is set in the system.",
            Text { font_size: 26, weight: Weight::Semibold, "Zażółć gęślą jaźń 你好 🎉" }
            Text { bold: true, align: Align::Center, "In the middle" }
            Text { max_lines: 1, text: LONG }
        }
        Card {
            row: ROWS[2],
            how: "Each word looks as it says.",
            Text {
                spans: [
                    Span::new("Bold").bold(),
                    ", ".into(),
                    Span::new("italic").italic(),
                    ", ".into(),
                    Span::new("underlined").underline(),
                    ", ".into(),
                    Span::new("struck").strike(),
                    ", ".into(),
                    Span::new("red").color(Color::Danger),
                    " and ".into(),
                    Span::new("marked").background(Color::Warning.alpha(0.4)),
                ],
            }
        }
        Card {
            row: ROWS[3],
            how: "Tap the name: it counts. Tap beside it: nothing. The link opens a browser. A screen reader names both as links.",
            Text {
                spans: [
                    "Ask ".into(),
                    Span::new("@ada").bold().color(Color::Accent).on_click(move || tapped.update(|count| *count += 1)),
                    " or read ".into(),
                    Span::link("the guide", "https://docs.uxide.dev/"),
                ],
            }
            Text { "Asked {tapped} times" }
        }
        Card {
            row: ROWS[4],
            how: "Hold a word: it can be selected. The text ends with three dots after the second line.",
            Text { selectable: true, max_lines: 2, text: LONG }
        }
        Card {
            row: ROWS[5],
            how: "Sharp at every size, in three colors.",
            Row {
                gap: 16,
                align: Align::Center,
                Icon { path: icons::HEART, size: 18, color: Color::Danger }
                Icon { path: icons::HEART, size: 32, color: Color::Accent }
                Icon { path: icons::HEART, size: 48, color: Color::Success, stroke: 1 }
            }
        }
        Card {
            row: ROWS[6],
            how: "The logo with round corners, and a GIF that turns.",
            Row {
                gap: 16,
                Image { source: asset("icon.png"), width: 72, height: 72, corner_radius: 16, alt: "The logo of Uxide" }
                Image { source: asset("turns.gif"), width: 72, height: 72, alt: "A GIF that moves" }
            }
        }
        Card {
            row: ROWS[7],
            how: "It changes its color all the time. Android, Linux and Windows show only the first picture.",
            Image { source: asset("turns.png"), width: 72, height: 72, alt: "An APNG that moves" }
        }
        Card { row: ROWS[8], how: "Move a finger over the chart: it names the day under it.", Chart {} }
        Card { row: ROWS[9], how: "It turns smoothly.", Spinner {} }
        Card {
            row: ROWS[10],
            how: "Drag the line between both halves.",
            Split {
                size: split,
                min: 70,
                height: 90,
                View { padding: 8, grow: 1, background: Color::Accent.alpha(0.15), Text { "Left" } }
                View { padding: 8, grow: 1, background: Color::Success.alpha(0.15), Text { "Right" } }
            }
        }
        Card {
            row: ROWS[11],
            how: "Turn on \"reduce motion\" in the settings of the system: the word changes, and the boxes above jump in place of gliding.",
            Text { text: || if reduced_motion() { "Less motion" } else { "All motion" } }
        }
        Card {
            row: ROWS[12],
            how: "All colors change at once. With \"System\" they follow the device, also while the app is open.",
            Segments {
                value: dark,
                options: [(Mode::System, "System"), (Mode::Light, "Light"), (Mode::Dark, "Dark")],
                label: "Colors",
            }
        }
        Card {
            row: ROWS[13],
            how: "A control that is written for each platform in its own language. The number beside it follows, and \"Three\" sets it.",
            Row {
                gap: 16,
                align: Align::Center,
                Steps { value: steps } else { StepsHere { value: steps } }
                Text { text: move || format!("{:.0}", steps.get()) }
                Button { on_click: move || steps.set(3.0), "Three" }
            }
        }
        Card {
            row: ROWS[14],
            how: "The name of this device, asked in Swift, Kotlin or JavaScript.",
            Text { text: about.device }
            Button {
                on_click:
                    move || Device::about().or(|| std::env::consts::OS.into()).then(|text| alert("This device", &text)),
                "Ask again"
            }
        }
    }
}

#[component(not(gtk, windows))]
fn Steps(value: Signal<f64>) -> impl IntoView {
    Native::new("Steps").swift("Steps").kotlin("dev.uxide.kitchensink.Steps").js("kitchen-steps").value(value)
}

/// The same in Rust: `gtk/steps_here.rs` and `windows/steps_here.rs`.
#[component(gtk, windows)]
fn StepsHere(value: Signal<f64>) -> impl IntoView;

#[component]
fn Chart() -> impl IntoView {
    const DAYS: [(&str, f64); 7] =
        [("Mon", 4.0), ("Tue", 7.0), ("Wed", 5.0), ("Thu", 9.0), ("Fri", 6.0), ("Sat", 2.0), ("Sun", 3.0)];
    let held = signal(None::<usize>);
    let width = signal(1.0);
    let shapes = move |size: Size| {
        width.set(size.width);
        let step = size.width / DAYS.len() as f64;
        let bars = DAYS.iter().enumerate().flat_map(|(at, (day, value))| {
            let (x, height) = (at as f64 * step, value * 9.0);
            let color = if held.get() == Some(at) { Color::Danger } else { Color::Accent };
            [
                Shape::bar(x + 6.0, 90.0 - height, step - 12.0, height).fill(color),
                Shape::text(*day, x + 8.0, 96.0).fill(Color::SecondaryText),
            ]
        });
        bars.collect::<Vec<_>>()
    };
    ux! {
        Canvas {
            label: "A chart of seven days",
            height: 116,
            shapes: shapes,
            on_hold: move |place: Option<Point>| {
                held.set(place.map(|place| ((place.x / width.get_untracked() * 7.0).max(0.0) as usize).min(6)));
            },
        }
        Text { text: move || held.get().map_or("No day".into(), |at| format!("{}: {}", DAYS[at].0, DAYS[at].1)) }
    }
}
