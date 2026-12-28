//! What the server has said.

use uxide::prelude::*;

use crate::desk::{Answer, Desk, Outcome};
use crate::json;
use crate::parts::MONO;

/// More than this makes a window slow, and nobody reads it. The file has all of it.
const SHOWN: usize = 200_000;

#[component]
pub fn AnswerView(desk: Desk) -> impl IntoView {
    ux! {
        View {
            grow: 1,
            match desk.outcome.get() {
                Outcome::Nothing => {
                    Message {
                        text:
                            format!("Send the request with {}, and the answer is here.", shortcut_label("Ctrl+Enter")),
                    }
                }
                Outcome::Waiting => {
                    View {
                        grow: 1,
                        align: Align::Center,
                        justify: Justify::Center,
                        Spinner { label: "Waiting for the answer" }
                    }
                }
                Outcome::Failed(error) => {
                    View {
                        grow: 1,
                        padding: 24,
                        gap: 6,
                        align: Align::Center,
                        justify: Justify::Center,
                        Text { bold: true, color: Color::Danger, "No answer" }
                        Text { selectable: true, align: Align::Center, "{error}" }
                    }
                }
                Outcome::Answered(answer) => { Answered { answer } }
            }
        }
    }
}

#[component]
fn Message(text: String) -> impl IntoView {
    ux! {
        View {
            grow: 1,
            align: Align::Center,
            justify: Justify::Center,
            Text { color: Color::SecondaryText, "{text}" }
        }
    }
}

fn size(bytes: usize) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{} KB", format::decimal(bytes as f64 / 1e3, 1)),
        _ => format!("{} MB", format::decimal(bytes as f64 / 1e6, 1)),
    }
}

/// What a status means, for those that people meet.
fn meaning(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        422 => "Unprocessable Content",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "",
    }
}

fn status_color(status: u16) -> Color {
    match status {
        0..300 => Color::Success,
        300..400 => Color::Accent,
        400..500 => Color::Warning,
        _ => Color::Danger,
    }
}

#[component]
fn Answered(answer: Answer) -> impl IntoView {
    let Answer { response, milliseconds } = answer;
    let shows_headers = signal(false);
    let (status, length, count) = (response.status, response.body.len(), response.headers.len());
    let mime = response.header("Content-Type").unwrap_or_default().split(';').next().unwrap_or_default().to_string();
    let body = String::from_utf8(response.body.clone()).ok();
    let pretty = body.as_deref().and_then(json::pretty);
    let text = pretty.clone().or(body);
    let copied = text.clone().unwrap_or_default();
    let contents = response.body.clone();
    let save = move || {
        let end = if mime.contains("json") {
            "json"
        } else if mime.starts_with("text/html") {
            "html"
        } else {
            "txt"
        };
        save_file(&format!("answer.{end}"), &mime, contents.clone(), |saved| {
            if let Err(error) = saved {
                alert("Not saved", &error);
            }
        });
    };
    let headers = stored(response.headers.clone());
    let time = if milliseconds < 1_000.0 {
        format!("{milliseconds:.0} ms")
    } else {
        format!("{} s", format::decimal(milliseconds / 1e3, 2))
    };
    ux! {
        View {
            grow: 1,
            Row {
                padding: 12,
                gap: 14,
                align: Align::Center,
                View {
                    padding_x: 8,
                    padding_y: 3,
                    corner_radius: 6,
                    background: status_color(status).alpha(0.16),
                    Text { bold: true, color: status_color(status), text: format!("{status} {}", meaning(status)) }
                }
                Text { color: Color::SecondaryText, "{time}" }
                Text { color: Color::SecondaryText, text: size(length) }
                View { grow: 1 }
                Segments {
                    value: shows_headers,
                    options: [(false, "Body".to_string()), (true, format!("Headers ({count})"))],
                    label: "Part of the answer",
                }
                Button { on_click: move || copy_to_clipboard(&copied), "Copy" }
                Button { on_click: save, "Save" }
            }
            if shows_headers.get() {
                ScrollView {
                    grow: 1,
                    padding_x: 12,
                    padding_bottom: 12,
                    gap: 4,
                    for (name, value) in headers.get() {
                        Text {
                            selectable: true,
                            font: MONO,
                            font_size: 14,
                            spans: [Span::new(format!("{name}: ")).bold(), Span::new(value)],
                        }
                    }
                }
            } else {
                Body { text: text.clone(), is_json: pretty.is_some(), length: length }
            }
        }
    }
}

#[component]
fn Body(text: Option<String>, is_json: bool, length: usize) -> impl IntoView {
    let Some(text) = text else {
        return ux! { Message { text: format!("{} that are not text. Save them to look at them.", size(length)) } }
            .into_view();
    };
    if text.is_empty() {
        return ux! { Message { text: "The answer has no body." } }.into_view();
    }
    let mut end = text.len().min(SHOWN);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let (is_cut, shown) = (end < text.len(), &text[..end]);
    let spans = if is_json { json::colored(shown) } else { vec![Span::new(shown)] };
    ux! {
        ScrollView {
            grow: 1,
            padding_x: 12,
            padding_bottom: 12,
            gap: 12,
            Text { selectable: true, font: MONO, font_size: 14, spans: spans }
            if is_cut {
                Text { color: Color::SecondaryText, "This is only the beginning. Save the answer to have all of it." }
            }
        }
    }
    .into_view()
}
