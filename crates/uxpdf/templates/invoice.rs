use serde::Deserialize;
use uxpdf::prelude::*;

#[derive(Deserialize)]
struct Input {
    number: String,
    issued: String,
    due: String,
    seller: Company,
    buyer: Company,
    items: Vec<Position>,
    /// In percent.
    tax: f64,
    currency: String,
    note: Option<String>,
    /// `{"accent": "#0B7285"}` makes it look like your company.
    #[serde(default)]
    theme: Theme,
}

#[derive(Deserialize)]
struct Company {
    name: String,
    address: Vec<String>,
    tax_number: Option<String>,
    account: Option<String>,
}

#[derive(Deserialize)]
struct Position {
    name: String,
    details: Option<String>,
    quantity: f64,
    price: f64,
}

const NUMBERS: Numbers = Numbers::ENGLISH;

#[component]
fn Label(text: &str) {
    uxpdf! { Text { font_size: 8, letter_spacing: 0.6, color: Color::MUTED, { text.to_uppercase() } } }
}

#[component]
fn Party(title: &str, company: &Company) {
    uxpdf! {
        View { grow: 1, gap: 2,
            Label { text: title }
            Text { bold: true, "{company.name}" }
            for line in &company.address { "{line}" }
            if let Some(number) = &company.tax_number { "Tax number {number}" }
        }
    }
}

#[component]
fn Sum(name: &str, value: String, is_total: bool) {
    let size = if is_total { 14.0 } else { 10.5 };
    uxpdf! {
        Row { justify: Justify::SpaceBetween, align: Align::Center, padding_y: 3, bold: is_total,
            Text { "{name}" }
            Text { font_size: size, "{value}" }
        }
    }
}

#[pdf(name = invoice, theme = input.theme.clone(), title = format!("Invoice {}", input.number), language = "en", margin_bottom = 64)]
fn Invoice(input: Json<Input>) {
    let net: f64 = input.items.iter().map(|item| item.quantity * item.price).sum();
    let tax = net * input.tax / 100.0;
    let show = |value: f64| format!("{} {}", NUMBERS.show(value, 2), input.currency);
    let seller = input.seller.name.clone();
    uxpdf! {
        EachPage(page, total) {
            Text { place: Place::BottomLeft, offset_x: 24, font_size: 8, color: Color::MUTED, "{seller}" }
            Text { place: Place::BottomRight, offset_x: -24, font_size: 8, color: Color::MUTED, "Page {page} of {total}" }
        }
        Row { justify: Justify::SpaceBetween,
            Heading { color: Color::ACCENT, "Invoice" }
            View { align: Align::End, gap: 2,
                Text { bold: true, font_size: 13, "{input.number}" }
                Text { color: Color::MUTED, "Issued {input.issued}" }
                Text { color: Color::MUTED, "Due {input.due}" }
            }
        }
        Row { gap: 32, padding_y: 28,
            Party { title: "From", company: &input.seller }
            Party { title: "To", company: &input.buyer }
        }
        Table { columns: [Column::share(1), Column::fit().end(), Column::fit().end(), Column::fit().end()],
            TableHead { "Description" "Quantity" "Price" "Amount" }
            for item in &input.items {
                TableRow {
                    View {
                        Text { "{item.name}" }
                        if let Some(details) = &item.details {
                            Text { font_size: 8.5, color: Color::MUTED, "{details}" }
                        }
                    }
                    "{item.quantity}"
                    { NUMBERS.show(item.price, 2) }
                    { NUMBERS.show(item.quantity * item.price, 2) }
                }
            }
        }
        Row { padding_top: 16, keep_together: true,
            View { grow: 1, padding_right: 32, gap: 4,
                if let Some(account) = &input.seller.account {
                    Label { text: "Payment" }
                    "Please transfer the total to {account}"
                    "with the number {input.number}."
                }
                if let Some(note) = &input.note { Text { color: Color::MUTED, padding_top: 8, "{note}" } }
            }
            View { width: 210,
                Sum { name: "Net", value: show(net), is_total: false }
                Sum { name: "Tax", value: show(tax), is_total: false }
                Rule { background: Color::ACCENT, height: 1.5 }
                Sum { name: "Total", value: show(net + tax), is_total: true }
            }
        }
    }
}

uxpdf::generators!(Invoice);
