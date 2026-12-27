use serde::Deserialize;
use uxpdf::prelude::*;

#[derive(Deserialize)]
struct Input {
    event: String,
    place: String,
    date: String,
    doors: String,
    /// What the QR code says, followed by the number of the ticket.
    address: String,
    guests: Vec<Guest>,
}

#[derive(Deserialize)]
struct Guest {
    name: String,
    seat: String,
    code: String,
}

#[component]
fn Fact(name: &str, value: &str) {
    uxpdf! {
        View {
            Text { font_size: 7, color: Color::MUTED, "{name}" }
            Text { bold: true, "{value}" }
        }
    }
}

// One page for each guest, in the size of a ticket.
#[pdf(name = tickets, size = PageSize::millimeters(210.0, 74.0), margin = 0, theme = Theme::new(Color::hex(0x5F3DC4)), title = input.event.clone(), language = "en")]
fn Tickets(input: Json<Input>) {
    uxpdf! {
        for guest in &input.guests {
            Row { height: 209, align: Align::Stretch,
                View { grow: 1, padding: 24, background: Color::ACCENT, color: Color::ON_ACCENT, justify: Justify::SpaceBetween,
                    View {
                        Text { font_size: 24, bold: true, line_height: 1.1, "{input.event}" }
                        Text { opacity: 0.85, padding_top: 6, "{input.place}" }
                    }
                    Text { font_size: 13, "{input.date}" }
                }
                Row { width: 270, padding: 24, gap: 18, align: Align::Center,
                    View { grow: 1, gap: 9,
                        Fact { name: "Name", value: &guest.name }
                        Fact { name: "Seat", value: &guest.seat }
                        Fact { name: "Doors open", value: &input.doors }
                    }
                    View { align: Align::Center, gap: 4,
                        QrCode { data: format!("{}{}", input.address, guest.code), width: 104, alt: "The code for the entrance" }
                        Text { font_size: 8, letter_spacing: 1, "{guest.code}" }
                    }
                }
            }
        }
    }
}

uxpdf::generators!(Tickets);
