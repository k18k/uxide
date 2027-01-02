use uxide::prelude::*;
use uxv::Uxv;

const CITIES: [(&str, f64, f64); 6] = [
    ("Warsaw", 52.23, 21.01),
    ("Oslo", 59.91, 10.75),
    ("Lisbon", 38.72, -9.14),
    ("Cairo", 30.04, 31.24),
    ("Tokyo", 35.68, 139.69),
    ("New York", 40.71, -74.01),
];

#[derive(Clone, PartialEq, Uxv)]
struct Place {
    current: Current,
}

#[derive(Clone, PartialEq, Uxv)]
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
    set_theme(
        Theme::new()
            .color(Color::Accent, 0x0F766E, 0x5EEAD4)
            .color(Color::Background, 0xF1F5F9, 0x0B1220)
            .color(Color::Surface, 0xFFFFFF, 0x1E293B)
            .custom("warm", 0xEA580C, 0xFB923C)
            .custom("cold", 0x0284C7, 0x38BDF8),
    );
    let dark = signal(false);
    effect(move || set_theme_mode(if dark.get() { Mode::Dark } else { Mode::System }));
    // Cached for ten minutes: reloading the app does not ask the server again.
    let weather = query_options::<Vec<Place>>("weather", QueryOptions::new().stale_time(600_000), forecast);
    // On a computer there is room for more than one beside each other.
    let columns = memo(|| if wide() { 3 } else { 1 });

    ux! {
        Stack {
            title: "Weather",
            ScrollView {
                padding: 16,
                gap: 12,
                Text { font_size: 34, bold: true, "Today" }
                Text { color: Color::SecondaryText, "Six cities, one request" }
                Row {
                    padding: 16,
                    align: Align::Center,
                    background: Color::Surface,
                    corner_radius: 18,
                    Text { grow: 1, font_size: 17, "Dark mode" }
                    Switch { value: dark }
                }
                match weather.get() {
                    Load::Loading => { Spinner {} }
                    Load::Failed(error) => { Text { color: Color::Danger, "{error}" } }
                    Load::Ready(places) => {
                        for line in lines(&CITIES.into_iter().zip(places.clone()).collect::<Vec<_>>(), columns.get()) {
                            Row {
                                gap: 12,
                                for (city, place) in line {
                                    View { grow: 1, City { name: city.0, place: place } }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Cuts a list into lines of this many.
fn lines<T: Clone>(all: &[T], columns: usize) -> Vec<Vec<T>> {
    all.chunks(columns).map(<[T]>::to_vec).collect()
}

// Any SVG icon works: paste its path.
const SUN: &str = "M12 17a5 5 0 1 0 0-10 5 5 0 0 0 0 10Z M12 1v2 M12 21v2 M4.2 4.2l1.4 1.4 M18.4 18.4l1.4 1.4 \
                   M1 12h2 M21 12h2 M4.2 19.8l1.4-1.4 M18.4 5.6l1.4-1.4";
const CLOUD: &str = "M18 10h-1.26A8 8 0 1 0 9 20h9a5 5 0 0 0 0-10z";

#[component]
fn City(name: &'static str, place: Place) -> impl IntoView {
    let temperature = place.current.temperature_2m;
    let wind = place.current.wind_speed_10m;
    let warm = temperature >= 10.0;
    let tint = if warm { Color::Custom("warm") } else { Color::Custom("cold") };

    ux! {
        Row {
            on_click: move || push(name, move || ux! { Details { temperature: temperature, wind: wind } }),
            padding: 16,
            gap: 14,
            align: Align::Center,
            background: Color::Surface,
            corner_radius: 18,
            Icon { path: if warm { SUN } else { CLOUD }, size: 30, color: tint }
            View {
                grow: 1,
                gap: 2,
                Text { font_size: 19, bold: true, "{name}" }
                Text { font_size: 14, color: Color::SecondaryText, "Wind {wind} km/h" }
            }
            Text { font_size: 26, bold: true, color: tint, "{temperature}°" }
        }
    }
}

#[component]
fn Details(temperature: f64, wind: f64) -> impl IntoView {
    let warm = temperature >= 10.0;
    let tint = if warm { Color::Custom("warm") } else { Color::Custom("cold") };

    ux! {
        View {
            padding: 32,
            gap: 12,
            align: Align::Center,
            Icon { path: if warm { SUN } else { CLOUD }, size: 96, color: tint }
            Text { font_size: 72, bold: true, "{temperature}°" }
            Text { font_size: 17, color: Color::SecondaryText, "Wind {wind} km/h" }
            Button { on_click: move || share(&format!("It is {temperature} °C here!")), "Share" }
        }
    }
}

#[uxide::main(ios, android, web, gtk, windows, mac)]
fn main() {
    uxide::launch(App);
}

#[cfg(test)]
mod tests {
    use uxide::headless::Headless;

    use super::{App, forecast};

    #[test]
    fn shows_the_temperature() {
        let app = Headless::mount(App);
        let answer = r#"[{"current": {"temperature_2m": 5.5, "wind_speed_10m": 4.0}}]"#;
        app.respond(&forecast().url, Ok((200, answer)));
        assert!(app.texts().iter().any(|text| text.contains("5.5")));
    }
}
