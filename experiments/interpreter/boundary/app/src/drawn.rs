//! Drawings, menus and covers, and what a component asks the app about.

use uxide::prelude::*;
use uxide::{Gradient, address, app_info, theme};

#[derive(Route, Clone, PartialEq)]
pub enum Page {
    #[route("/")]
    Home,
    #[route("/orders/{id}")]
    Order { id: u32 },
}

#[native_module(ios, android, web)]
trait Reader {
    fn flash(view: ElementRef) -> bool;
}

#[patch::component(patchable = "app")]
pub fn Drawn() -> impl IntoView {
    let values = signal(vec![30.0, 60.0, 45.0]);
    let (said, busy, locked, columns) =
        (signal(String::from("nothing")), signal(false), signal(false), signal(2_usize));
    let chart = element_ref();
    cover(locked, move || {
        ux! {
            View { padding: 80, gap: 12, background: Gradient::radial([Color::Surface, Color::Accent]),
                Text { "Locked, {said}" }
                Button { on_click: move || sheet(|| ux! { View { padding: 40, Text { "Ask Ada" } Button { on_click: dismiss, "Good" } } }), "Help" }
                Button { on_click: move || locked.set(false), "Unlock" }
            }
        }
    });
    let shapes = move |size: Size| {
        let step = size.width / values.with(Vec::len) as f64;
        let bar = |(at, value): (usize, f64)| {
            let color = if at == 1 {
                Gradient::vertical([Color::Accent, Color::Warning]).into()
            } else {
                Fill::from(Color::Accent.alpha(0.5))
            };
            Shape::bar(at as f64 * step, size.height - value, step - 8.0, value).corner_radius(6).fill(color)
        };
        let mut all: Vec<Shape> = values.get().into_iter().enumerate().map(bar).collect();
        all.push(Shape::line([(0, 0), (40, 30), (90, 10)], 2, Color::Danger).dashed(4).opacity(0.7));
        all.push(Shape::path("M10 10C20 0 30 0 40 10Z", Color::Success).stroke(1, Color::Text));
        all.push(
            Shape::text(format!("{} bars", values.with(Vec::len)), size.width / 2.0, 20)
                .align(Align::Center)
                .weight(Weight::Bold),
        );
        all
    };
    let actions = move || {
        [
            MenuItem::new("Busy", move || busy.update(|busy| *busy = !*busy)).checked(busy.get()),
            MenuItem::new("Delete", move || said.set("deleted".into())).destructive().disabled(busy.get()),
        ]
    };
    ux! {
        ScrollView { padding: 16, gap: 8,
            Text { "Said: {said}, busy: {busy}" }
            Canvas {
                element_ref: chart, height: 120, label: "Chart", shapes: shapes,
                on_hold: move |place: Option<Point>| said.set(place.map_or("let go".into(), |place| format!("at {} {}", place.x, place.y))),
            }
            View { label: "Card", height: 60, corner_radius: 12,
                background: move || if busy.get() { Fill::from(Color::Surface) } else { Gradient::diagonal([(0.2, Color::Accent), (1.0, Color::Clear)]).into() }
            }
            View { height: 20, background: Gradient::horizontal([Color::Danger, Color::Warning, Color::Success]) }
            View { height: 20, background: Gradient::rising([Color::hex(0x7C3AED), Color::Accent.alpha(0.3)]) }
            Button { on_click: move || values.update(|values| values.push(80.0)), "One more bar" }
            Button { menu: actions, "Menu" }
            Button { on_click: move || locked.set(true), "Lock" }
            Button { on_click: move || Reader::flash(chart).or(|| false).then(move |ok| said.set(format!("flashed {ok}"))), "Flash" }
            Button { on_click: move || uxide::go(Page::Order { id: 7 }), "Order 7" }
            Text { text: move || format!("Here: {}", address()) }
            Text { text: move || format!("Accent {:?}, font {:?}", theme().colors_of(Color::Accent), theme().font_family()) }
            Button { on_click: || set_theme(Theme::new().color(Color::Accent, 0x0B7285, 0x66D9E8)), "Teal" }
            Text { text: format!("{} in {}", app_info().name, language()) }
            Button { on_click: move || columns.set(3), "Three columns" }
            List { height: 120, count: 6, columns: columns, gap: 4, row: |index: Signal<usize>| ux! { Text { "#{index}" } } }
        }
    }
}

/// The native part around it, with the routes.
#[component]
pub fn DrawnApp() -> impl IntoView {
    set_theme(Theme::new().color(Color::Accent, 0xC2410C, 0xFB923C));
    uxide::routes(
        || Page::Home,
        |page| {
            if let Page::Order { id } = page {
                push("Order", move || ux! { Text { "Order {id}" } });
            }
        },
    );
    ux! { Stack { title: "Drawn", { Drawn() } } }
}
