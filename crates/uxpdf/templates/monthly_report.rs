use serde::Deserialize;
use uxpdf::prelude::*;

#[derive(Deserialize)]
struct Input {
    month: String,
    summary: String,
    days: Vec<Day>,
}

#[derive(Deserialize)]
struct Day {
    name: String,
    orders: u32,
    total: f64,
}

#[component]
fn Figure(name: &str, value: String) {
    uxpdf! {
        View { grow: 1, padding: 12, gap: 2, background: Color::SURFACE, corner_radius: 6,
            Text { font_size: 8.5, color: Color::MUTED, "{name}" }
            Text { font_size: 18, bold: true, "{value}" }
        }
    }
}

#[pdf(name = monthly_report, theme = Theme::new(Color::hex(0xC2410C)), title = format!("Report for {}", input.month), language = "en")]
fn MonthlyReport(input: Json<Input>) {
    let total: f64 = input.days.iter().map(|day| day.total).sum();
    let orders: u32 = input.days.iter().map(|day| day.orders).sum();
    let best = input.days.iter().fold(0.0, |best: f64, day| best.max(day.total));
    let bars: Vec<(String, f64)> =
        input.days.iter().enumerate().map(|(index, day)| (format!("{}", index + 1), day.total)).collect();
    let month = input.month.clone();
    uxpdf! {
        EachPage(page, total_pages) {
            if page > 1 { Text { offset_x: 24, font_size: 8, color: Color::MUTED, "Report for {month}" } }
            Text { place: Place::BottomRight, offset_x: -24, font_size: 8, color: Color::MUTED, "{page} / {total_pages}" }
        }
        Heading { "Report for {input.month}" }
        Text { "{input.summary}" }
        Row { gap: 12, padding_y: 16,
            Figure { name: "Income", value: Numbers::ENGLISH.show(total, 2) }
            Figure { name: "Orders", value: orders.to_string() }
            Figure { name: "Best day", value: Numbers::ENGLISH.show(best, 2) }
        }
        Heading { level: 2, "Income by day" }
        BarChart { data: bars, height: 120, show: |value| Numbers::ENGLISH.show(value, 0), alt: "Income for each day of the month" }
        Heading { level: 2, "All days" }
        Table { columns: [Column::share(1), Column::fit().end(), Column::points(90).end()],
            TableHead { "Day" "Orders" "Income" }
            for day in &input.days {
                TableRow { bold: day.total == best,
                    "{day.name}"
                    "{day.orders}"
                    { Numbers::ENGLISH.show(day.total, 2) }
                }
            }
        }
    }
}

uxpdf::generators!(MonthlyReport);
