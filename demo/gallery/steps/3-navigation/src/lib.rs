use kovar::prelude::*;
use serde::{Deserialize, Serialize};

const API: &str = "https://openaccess-api.clevelandart.org/api/artworks/?cc0=1&has_image=1\
                   &fields=title,id,creators,creation_date,images,did_you_know,url";

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Artwork {
    title: String,
    creation_date: Option<String>,
    creators: Vec<Creator>,
    images: Images,
    did_you_know: Option<String>,
    url: String,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Creator {
    description: String,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Images {
    web: Picture,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Picture {
    url: String,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Page {
    data: Vec<Artwork>,
}

impl Artwork {
    /// "Claude Monet (French, 1840–1926)" is shown as "Claude Monet".
    fn artist(&self) -> String {
        let creator = self.creators.first().map(|creator| creator.description.as_str());
        creator.and_then(|text| text.split(" (").next()).unwrap_or("Unknown artist").to_string()
    }
}

#[component]
fn App() -> impl IntoView {
    set_theme(
        Theme::new()
            .color(Color::Background, 0xFAF7F2, 0x0E0D0C)
            .color(Color::Surface, 0xFFFFFF, 0x1C1A18)
            .color(Color::Text, 0x1C1917, 0xF5F0E8)
            .color(Color::SecondaryText, 0x78716C, 0xA8A29E)
            .color(Color::Accent, 0xB45309, 0xF2B263)
            .color(Color::OnAccent, 0xFFFFFF, 0x1B1205)
            .color(Color::Separator, 0xE7E5E4, 0x2A2725),
    );
    set_theme_mode(Mode::Dark);
    // The museum's server answers browsers only if every client says where it
    // comes from; browsers do that themselves.
    http::set_header("Origin", Some("http://localhost"));

    view! {
        Stack { title: "Atelier", Explore {} }
    }
}

#[component]
fn Explore() -> impl IntoView {
    let kind = signal("Painting");
    // One cached answer per kind: going back to a kind shows it at once.
    let works = query_with::<Page>(
        move || format!("works/{}", kind.get()),
        // Fresh for ten minutes; a failed request is tried twice more.
        QueryOptions::new().stale_time(600_000).retries(2),
        move || Request::get(format!("{API}&highlight=1&limit=12&type={}", kind.get())),
    );

    view! {
        ScrollView {
            padding: 20,
            gap: 18,
            Row {
                align: Align::Center,
                View {
                    grow: 1,
                    gap: 2,
                    Text { font_size: 12, bold: true, color: Color::Accent, "CLEVELAND MUSEUM OF ART" }
                    Text { font_size: 36, bold: true, "Discover" }
                }
            }
            Row {
                gap: 8,
                for name in ["Painting", "Print", "Photograph", "Drawing"] {
                    Chip { name: name, kind: kind }
                }
            }
            match works.get() {
                Load::Loading => { Spinner {} }
                Load::Failed(error) => { Text { color: Color::Danger, "{error}" } }
                Load::Ready(page) => {
                    for artwork in page.data.clone() {
                        Card { artwork: artwork }
                    }
                }
            }
        }
    }
}

#[component]
fn Chip(name: &'static str, kind: Signal<&'static str>) -> impl IntoView {
    view! {
        View {
            on_click: move || kind.set(name),
            padding: 10,
            corner_radius: 19,
            background: move || if kind.get() == name { Color::Accent } else { Color::Surface },
            Text {
                font_size: 14,
                bold: true,
                color: move || if kind.get() == name { Color::OnAccent } else { Color::SecondaryText },
                "{name}"
            }
        }
    }
}

#[component]
fn Card(artwork: Artwork) -> impl IntoView {
    let (title, artist) = (artwork.title.clone(), artwork.artist());
    let shown = artwork.clone();

    view! {
        View {
            on_click: move || open(&shown),
            background: Color::Surface,
            corner_radius: 24,
            Image { source: artwork.images.web.url.clone(), height: 240 }
            Row {
                padding: 16,
                gap: 12,
                align: Align::Center,
                View {
                    grow: 1,
                    gap: 3,
                    Text { font_size: 18, bold: true, max_lines: 2, "{title}" }
                    Text { font_size: 14, color: Color::SecondaryText, "{artist}" }
                }
            }
        }
    }
}

/// Opens a work on a screen of its own.
fn open(artwork: &Artwork) {
    let artwork = artwork.clone();
    push("", move || view! { Details { artwork: artwork } });
}

#[component]
fn Details(artwork: Artwork) -> impl IntoView {
    let (title, artist) = (artwork.title.clone(), artwork.artist());
    let date = artwork.creation_date.clone().unwrap_or_default();
    let fact = artwork.did_you_know.clone();
    let link = artwork.url.clone();
    let message = format!("{title} by {artist}: {link}");

    view! {
        ScrollView {
            padding: 20,
            gap: 16,
            Image { source: artwork.images.web.url.clone(), height: 380, corner_radius: 24 }
            Text { font_size: 28, bold: true, "{title}" }
            Text { font_size: 16, color: Color::SecondaryText, "{artist} · {date}" }
            if let Some(fact) = fact.clone() {
                View {
                    padding: 16,
                    gap: 6,
                    corner_radius: 18,
                    border: 1,
                    border_color: Color::Accent,
                    Text { font_size: 12, bold: true, color: Color::Accent, "DID YOU KNOW" }
                    Text { font_size: 15, line_height: 22, "{fact}" }
                }
            }
            Row {
                gap: 12,
                View {
                    on_click: move || share(&message),
                    grow: 1,
                    padding: 14,
                    align: Align::Center,
                    corner_radius: 16,
                    background: Color::Surface,
                    Text { bold: true, "Share" }
                }
            }
            Button { on_click: move || open_url(&link), "See it at the museum" }
        }
    }
}

#[kovar::main]
fn main() {
    kovar::launch(App);
}

#[cfg(test)]
mod tests {
    use kovar::headless::Headless;

    use super::{API, App};

    #[test]
    fn shows_the_works_the_museum_sends() {
        let app = Headless::mount(App);
        let work = r#"{"id": 1, "title": "Water Lilies", "creation_date": "1915", "did_you_know": null,
            "creators": [{"description": "Claude Monet (French, 1840–1926)"}],
            "images": {"web": {"url": "https://example.com/lilies.jpg"}}, "url": "https://example.com/1"}"#;
        let address = format!("{API}&highlight=1&limit=12&type=Painting");
        app.respond(&address, Ok((200, &format!(r#"{{"data": [{work}]}}"#))));
        assert!(app.texts().iter().any(|text| text.contains("Claude Monet")));
    }
}
