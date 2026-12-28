//! How the text will look.

use uxide::prelude::*;

use crate::markdown::{Block, Marker, blocks};

#[component]
pub fn Preview(text: Signal<String>) -> impl IntoView {
    ux! {
        ScrollView {
            grow: 1,
            padding: 24,
            gap: 12,
            for block in text.with(|text| blocks(text)) {
                BlockView { block }
            }
        }
    }
}

#[component]
fn BlockView(block: Block) -> impl IntoView {
    match block {
        Block::Heading(level, spans) => {
            let size = [30.0, 24.0, 20.0, 18.0, 17.0, 16.0][usize::from(level - 1).min(5)];
            ux! { View { padding_top: 6, Text { selectable: true, font_size: size, bold: true, spans: spans } } }
                .into_view()
        }
        Block::Paragraph(spans) => ux! { Text { selectable: true, line_height: 24, spans: spans } }.into_view(),
        Block::Item(depth, marker, spans) => {
            let is_done = marker == Marker::Task(true);
            let mark = match marker {
                Marker::Dot => "•".to_string(),
                Marker::Number(number) => number,
                Marker::Task(true) => "☑".to_string(),
                Marker::Task(false) => "☐".to_string(),
            };
            let color = if is_done { Color::SecondaryText } else { Color::Text };
            ux! {
                Row {
                    padding_start: 8.0 + depth as f64 * 24.0,
                    gap: 10,
                    Text { color: Color::SecondaryText, "{mark}" }
                    View { grow: 1, Text { selectable: true, line_height: 24, color: color, spans: spans } }
                }
            }
            .into_view()
        }
        Block::Quote(spans) => ux! {
            View {
                padding_start: 14,
                border_start: 3,
                border_color: Color::Accent,
                Text { selectable: true, color: Color::SecondaryText, line_height: 24, spans: spans }
            }
        }
        .into_view(),
        Block::Code(code) => ux! {
            View {
                padding: 14,
                corner_radius: 8,
                background: Color::Surface,
                Text { selectable: true, font: "monospace", font_size: 14, "{code}" }
            }
        }
        .into_view(),
        Block::Line => ux! { View { height: 1, background: Color::Separator } }.into_view(),
    }
}
