use serde::Deserialize;
use uxpdf::prelude::*;

#[derive(Deserialize)]
struct Input {
    from: Vec<String>,
    to: Vec<String>,
    place_and_date: String,
    subject: String,
    greeting: String,
    paragraphs: Vec<String>,
    closing: String,
    name: String,
    attachments: Vec<String>,
}

#[pdf(name = letter, title = input.subject.clone(), language = "en", margin = 64, font_size = 11)]
fn Letter(input: Json<Input>) {
    uxpdf! {
        View { align: Align::End, font_size: 9, color: Color::MUTED,
            for line in &input.from { "{line}" }
        }
        // The window of an envelope is 45 mm from the top.
        View { padding_top: 24, height: 130, for line in &input.to { "{line}" } }
        Text { align: Align::End, padding_bottom: 24, "{input.place_and_date}" }
        Text { bold: true, padding_bottom: 16, "{input.subject}" }
        "{input.greeting}"
        for paragraph in &input.paragraphs {
            Text { padding_top: 10, align: Align::Stretch, "{paragraph}" }
        }
        View { keep_together: true, padding_top: 20,
            "{input.closing}"
            Text { padding_top: 44, "{input.name}" }
        }
        if !input.attachments.is_empty() {
            View { padding_top: 24, font_size: 9, color: Color::MUTED,
                "Attached:"
                List { for attachment in &input.attachments { "{attachment}" } }
            }
        }
    }
}

uxpdf::generators!(Letter);
