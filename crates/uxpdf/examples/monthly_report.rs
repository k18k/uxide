//! `cargo run -p uxpdf --example monthly_report -- crates/uxpdf/examples/monthly_report.json`

use serde::Deserialize;
use uxpdf::prelude::*;

#[derive(Deserialize)]
struct Input {
    month: String,
    days: Vec<Day>,
}

#[derive(Deserialize)]
struct Day {
    name: String,
    orders: u32,
    total: f64,
}

const ACCENT: Color = Color::hex(0xC2410C);

#[component]
fn Header(title: &str) -> impl IntoPdfView {
    uxpdf! {
        View { padding_bottom: 16,
            Text { font_size: 26, bold: true, "{title}" }
            Text { color: Color::GRAY, "Orders and income by day" }
        }
    }
}

#[component]
fn Item(day: &Day) -> impl IntoPdfView {
    uxpdf! {
        View {
            Row { padding_y: 7,
                Text { grow: 1, "{day.name}" }
                Text { width: 80, align: Align::End, "{day.orders}" }
                Text { width: 100, align: Align::End, bold: day.total >= 1000.0, "{day.total:.2}" }
            }
            Rule {}
        }
    }
}

#[pdf(name = monthly_report, title = format!("Report for {}", input.month))]
fn MonthlyReport(input: Json<Input>) {
    let total: f64 = input.days.iter().map(|day| day.total).sum();
    uxpdf! {
        EachPage(page, total_pages) {
            Text { place: Place::BottomRight, font_size: 9, color: Color::GRAY, "page {page} / {total_pages}" }
        }
        Header { title: &input.month }
        for day in &input.days {
            Item { day }
        }
        Row { padding_top: 12, justify: Justify::SpaceBetween, align: Align::Center,
            Text { bold: true, "Total" }
            Text { bold: true, font_size: 16, color: ACCENT, "{total:.2}" }
        }
    }
}

uxpdf::generators!(MonthlyReport);
