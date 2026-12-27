use serde::Deserialize;
use uxpdf::prelude::*;

#[derive(Deserialize)]
struct Input {
    course: String,
    hours: u32,
    date: String,
    signed_by: Vec<Person>,
    people: Vec<String>,
}

#[derive(Deserialize)]
struct Person {
    name: String,
    role: String,
}

const GOLD: Color = Color::hex(0xB08D3C);

#[pdf(name = certificates, landscape = true, margin = 72, title = format!("Certificates: {}", input.course), language = "en")]
fn Certificates(input: Json<Input>) {
    uxpdf! {
        EachPage {
            View { height: 547, border: 2, border_color: GOLD, padding: 6,
                View { height: 535, border: 0.75, border_color: GOLD }
            }
        }
        for name in &input.people {
            View { height: 450, align: Align::Center, justify: Justify::SpaceBetween,
                Text { font_size: 11, letter_spacing: 4, color: GOLD, padding_top: 24, "CERTIFICATE" }
                View { align: Align::Center, gap: 10,
                    Text { color: Color::MUTED, "This certifies that" }
                    Text { font_size: 38, bold: true, "{name}" }
                    Rule { width: 240, background: GOLD }
                    Text { color: Color::MUTED, "has completed the course of {input.hours} hours" }
                    Text { font_size: 18, max_width: 460, align: Align::Center, "{input.course}" }
                    Text { color: Color::MUTED, "{input.date}" }
                }
                Row { gap: 80,
                    for person in &input.signed_by {
                        View { width: 170, align: Align::Center,
                            Rule { width: 170, background: Color::TEXT, height: 0.75 }
                            Text { padding_top: 6, "{person.name}" }
                            Text { font_size: 8.5, color: Color::MUTED, "{person.role}" }
                        }
                    }
                }
            }
        }
    }
}

uxpdf::generators!(Certificates);
