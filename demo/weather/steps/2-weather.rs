use kovar::prelude::*;
use serde::Deserialize;

const CITIES: [(&str, f64, f64); 6] = [
    ("Warsaw", 52.23, 21.01),
    ("Oslo", 59.91, 10.75),
    ("Lisbon", 38.72, -9.14),
    ("Cairo", 30.04, 31.24),
    ("Tokyo", 35.68, 139.69),
    ("New York", 40.71, -74.01),
];

#[derive(Clone, PartialEq, Deserialize)]
struct Place {
    current: Current,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Current {
    temperature_2m: f64,
    wind_speed_10m: f64,
}

/// One request for every city.
fn forecast() -> Request {
    let latitudes = CITIES.map(|city| city.1.to_string()).join(",");
    let longitudes = CITIES.map(|city| city.2.to_string()).join(",");
    Request::get(format!(
        "https://api.open-meteo.com/v1/forecast?latitude={latitudes}&longitude={longitudes}\
         &current=temperature_2m,wind_speed_10m"
    ))
}

#[component]
fn App() -> impl IntoView {
    set_theme(Theme::new().color(Color::Accent, 0x0F766E, 0x5EEAD4));
    // Cached for ten minutes: reloading the app does not ask the server again.
    let weather = query_options::<Vec<Place>>("weather", QueryOptions::new().stale_time(600_000), forecast);

    view! {
        Stack {
            title: "Weather",
            ScrollView {
                padding: 16,
                gap: 12,
                match weather.get() {
                    Load::Loading => { Spinner {} }
                    Load::Failed(error) => { Text { color: Color::Danger, "{error}" } }
                    Load::Ready(places) => {
                        for (city, place) in CITIES.into_iter().zip(places.clone()) {
                            City { name: city.0, place: place }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn City(name: &'static str, place: Place) -> impl IntoView {
    let temperature = place.current.temperature_2m;

    view! {
        Text { "{name}: {temperature} °C" }
    }
}

#[kovar::main]
fn main() {
    kovar::launch(App);
}

#[cfg(test)]
mod tests {
    use kovar::headless::Headless;

    use super::{App, forecast};

    #[test]
    fn shows_the_temperature() {
        let app = Headless::mount(App);
        let answer = r#"[{"current": {"temperature_2m": 5.5, "wind_speed_10m": 4.0}}]"#;
        app.respond(&forecast().url, Ok((200, answer)));
        assert!(app.texts().iter().any(|text| text.contains("5.5")));
    }
}
