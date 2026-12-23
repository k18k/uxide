use kovar::prelude::*;
use serde::{Deserialize, Serialize};

const API: &str = "https://openaccess-api.clevelandart.org/api/artworks/?cc0=1&has_image=1\
                   &fields=title,id,creators,creation_date,images,did_you_know,url";

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Artwork {
    title: String,
    creators: Vec<Creator>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Creator {
    description: String,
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
    // The museum's server answers browsers only if every client says where it
    // comes from; browsers do that themselves.
    http::set_header("Origin", Some("http://localhost"));

    view! {
        Stack { title: "Atelier", Explore {} }
    }
}

#[component]
fn Explore() -> impl IntoView {
    let works = query::<Page>("works", || Request::get(format!("{API}&highlight=1&limit=12&type=Painting")));

    view! {
        ScrollView {
            padding: 20,
            gap: 12,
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
fn Card(artwork: Artwork) -> impl IntoView {
    let (title, artist) = (artwork.title.clone(), artwork.artist());

    view! {
        Text { "{title}, {artist}" }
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
