use serde::{Deserialize, Serialize};
use uxide::prelude::*;

const API: &str = "https://openaccess-api.clevelandart.org/api/artworks/?cc0=1&has_image=1\
                   &fields=title,id,creators,creation_date,images,did_you_know,url";

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Artwork {
//# 4..
    id: u64,
//#
    title: String,
//# 3..
    creation_date: Option<String>,
//#
    creators: Vec<Creator>,
//# 2..
    images: Images,
//#
//# 3..
    did_you_know: Option<String>,
    url: String,
//#
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Creator {
    description: String,
}

//# 2..
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Images {
    web: Picture,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Picture {
    url: String,
}

//#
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

//# 4..
/// The works the user saved: shared with every screen, kept between launches.
#[derive(Clone, Copy)]
struct Saved(Signal<Vec<Artwork>>);

impl Saved {
    fn load() -> Self {
        Saved(signal(storage::get_json("saved").unwrap_or_default()))
    }

    fn has(self, id: u64) -> bool {
        self.0.with(|works| works.iter().any(|work| work.id == id))
    }

    fn toggle(self, artwork: &Artwork) {
        self.0.update(|works| match works.iter().position(|work| work.id == artwork.id) {
            Some(index) => drop(works.remove(index)),
            None => works.push(artwork.clone()),
        });
        storage::set_json("saved", &self.0.get_untracked());
        haptic();
    }
}

//#
#[component]
fn App() -> impl IntoView {
//# 2..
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
//#
    // The museum's server answers browsers only if every client says where it
    // comes from; browsers do that themselves.
    http::set_header("Origin", Some("http://localhost"));
//# 4..
    let saved = Saved::load();
    provide_context(saved);
//#

    ux! {
//# 1..3
        Stack { title: "Atelier", Explore {} }
//#
//# 4..
        Tabs {
            Tab {
                title: "Explore",
                icon: icons::HOME,
                Stack { title: "Atelier", Explore {} }
            }
//#
//# 5..
            Tab {
                title: "Search",
                icon: icons::SEARCH,
                Stack { title: "Search", Search {} }
            }
//#
//# 4..
            Tab {
                title: "Saved",
                icon: icons::HEART,
                badge: move || saved.0.with(|works| if works.is_empty() { String::new() } else { works.len().to_string() }),
                Stack { title: "Saved", Collection {} }
            }
        }
//#
    }
}

//# 1..1
#[component]
fn Explore() -> impl IntoView {
    let works = query::<Page>("works", || Request::get(format!("{API}&highlight=1&limit=12&type=Painting")));

    ux! {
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

    ux! {
        Text { "{title}, {artist}" }
    }
}
//#
//# 2..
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

    ux! {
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
//#
//# 6..
                View {
                    on_click: move || sheet(Settings),
                    label: "Settings",
                    padding: 10,
                    corner_radius: 22,
                    background: Color::Surface,
                    Icon { path: icons::SETTINGS, size: 24 }
                }
//#
//# 2..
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
    ux! {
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
//#
//# 3..
    let shown = artwork.clone();
//#
//# 4..
    let saved = use_context::<Saved>();
    let (id, kept) = (artwork.id, artwork.clone());
//#
//# 2..

    ux! {
        View {
//#
//# 3..
            on_click: move || open(&shown),
//#
//# 2..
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
//#
//# 4..
                View {
                    on_click: move || saved.toggle(&kept),
                    label: "Saved",
                    selected: move || saved.has(id),
                    padding: 8,
                    Icon {
                        path: icons::HEART,
                        size: 26,
                        color: move || if saved.has(id) { Color::Accent } else { Color::SecondaryText },
                    }
                }
//#
//# 2..
            }
        }
    }
}
//#
//# 3..

/// Opens a work on a screen of its own.
fn open(artwork: &Artwork) {
    let artwork = artwork.clone();
    push("", move || ux! { Details { artwork: artwork } });
}

#[component]
fn Details(artwork: Artwork) -> impl IntoView {
    let (title, artist) = (artwork.title.clone(), artwork.artist());
    let date = artwork.creation_date.clone().unwrap_or_default();
    let fact = artwork.did_you_know.clone();
    let link = artwork.url.clone();
    let message = format!("{title} by {artist}: {link}");
//#
//# 4..
    let saved = use_context::<Saved>();
    let (id, kept) = (artwork.id, artwork.clone());
//#
//# 7..
    // The rating is kept per work.
    let stars = signal(storage::get_json(&format!("stars/{id}")).unwrap_or(0.0));
    effect(move || storage::set_json(&format!("stars/{id}"), &stars.get()));
//#
//# 3..

    ux! {
        ScrollView {
            padding: 20,
            gap: 16,
            Image { source: artwork.images.web.url.clone(), height: 380, corner_radius: 24 }
            Text { font_size: 28, bold: true, "{title}" }
            Text { font_size: 16, color: Color::SecondaryText, "{artist} · {date}" }
//#
//# 7..
            Rating { value: stars }
//#
//# 3..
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
//#
//# 4..
                View {
                    on_click: move || saved.toggle(&kept),
                    grow: 1,
                    padding: 14,
                    align: Align::Center,
                    corner_radius: 16,
                    background: Color::Accent,
                    Text {
                        bold: true,
                        color: Color::OnAccent,
                        text: move || if saved.has(id) { "Saved".to_string() } else { "Save".to_string() },
                    }
                }
//#
//# 3..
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
//#
//# 7..

/// Five stars, drawn by each platform's own code: Swift in `ios/`, Kotlin in
/// `android/`, a custom element in `web/`.
#[component]
fn Rating(value: Signal<f64>) -> impl IntoView {
    Native::new("Rating").swift("Rating").kotlin("com.example.gallery.Rating").js("gallery-rating").value(value)
}
//#
//# 5..

#[component]
fn Search() -> impl IntoView {
    let typed = signal(String::new());
    let asked = signal(String::new());
    let found = query_with::<Page>(
        move || format!("search/{}", asked.get()),
        QueryOptions::new().retries(2),
        move || Request::get(format!("{API}&limit=15&q={}", asked.get().replace(' ', "+"))),
    );

    ux! {
        ScrollView {
            padding: 20,
            gap: 14,
            TextInput {
                value: typed,
                placeholder: "Monet, Japan, flowers…",
                plain: true,
                on_submit: move || asked.set(typed.get()),
            }
            if asked.get().is_empty() {
                Hint { icon: icons::SEARCH, text: "Search 60,000 works of art" }
            } else {
                match found.get() {
                    Load::Loading => { Spinner {} }
                    Load::Failed(error) => { Text { color: Color::Danger, "{error}" } }
                    Load::Ready(page) => {
                        for artwork in page.data.clone() {
                            Line { artwork: artwork }
                        }
                    }
                }
            }
        }
    }
}
//#
//# 4..

#[component]
fn Collection() -> impl IntoView {
    let saved = use_context::<Saved>();

    ux! {
        ScrollView {
            padding: 20,
            gap: 14,
            if saved.0.with(Vec::is_empty) {
                Hint { icon: icons::HEART, text: "Works you save appear here" }
            } else {
                for artwork in saved.0.get() {
                    Line { artwork: artwork }
                }
                Button {
                    on_click: move || confirm("Remove all saved works?", "This cannot be undone.", move || {
                        saved.0.set(Vec::new());
                        storage::remove("saved");
                    }),
                    "Remove all"
                }
            }
        }
    }
}

/// A work as one line of a list.
#[component]
fn Line(artwork: Artwork) -> impl IntoView {
    let (title, artist) = (artwork.title.clone(), artwork.artist());
    let shown = artwork.clone();

    ux! {
        Row {
            on_click: move || open(&shown),
            padding: 10,
            gap: 14,
            align: Align::Center,
            background: Color::Surface,
            corner_radius: 18,
            Image { source: artwork.images.web.url.clone(), width: 64, height: 64, corner_radius: 12 }
            View {
                grow: 1,
                gap: 2,
                Text { font_size: 16, bold: true, max_lines: 1, "{title}" }
                Text { font_size: 13, color: Color::SecondaryText, "{artist}" }
            }
            Icon { path: icons::CHEVRON_RIGHT, size: 20, color: Color::SecondaryText }
        }
    }
}

#[component]
fn Hint(icon: &'static str, text: &'static str) -> impl IntoView {
    ux! {
        View {
            padding: 48,
            gap: 12,
            align: Align::Center,
            Icon { path: icon, size: 44, color: Color::SecondaryText }
            Text { color: Color::SecondaryText, align: Align::Center, "{text}" }
        }
    }
}
//#
//# 6..

#[component]
fn Settings() -> impl IntoView {
    let dark = signal(true);
    effect(move || set_theme_mode(if dark.get() { Mode::Dark } else { Mode::Light }));

    ux! {
        View {
            padding: 24,
            gap: 18,
            Text { font_size: 22, bold: true, "Appearance" }
            Row {
                align: Align::Center,
                Text { grow: 1, "Dark mode" }
                Switch { value: dark }
            }
            Text {
                font_size: 13,
                color: Color::SecondaryText,
                "Open-access art from the Cleveland Museum of Art. Built with Uxide."
            }
            Button { on_click: dismiss, "Done" }
        }
    }
}
//#

#[uxide::main]
fn main() {
    uxide::launch(App);
}

#[cfg(test)]
mod tests {
    use uxide::headless::Headless;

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
