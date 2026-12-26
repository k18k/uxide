use uxide::prelude::*;

const DARK: &str = "settings.dark";

/// Shows the app as it was left.
pub fn restore() {
    if let Some(dark) = storage::get_json::<bool>(DARK) {
        set_theme_mode(if dark { Mode::Dark } else { Mode::Light });
    }
}

#[component]
pub fn Settings() -> impl IntoView {
    let dark = signal(theme_mode() == Mode::Dark);
    effect(move || {
        // Nothing is stored until the user has chosen.
        if dark.get() != (theme_mode() == Mode::Dark) {
            set_theme_mode(if dark.get() { Mode::Dark } else { Mode::Light });
            storage::set_json(DARK, &dark.get());
        }
    });
    let AppInfo { version, build, .. } = app_info();
    ux! {
        ScrollView {
            padding: 24,
            gap: 24,
            Row {
                align: Align::Center,
                Text { grow: 1, "Dark mode" }
                Switch { value: dark, label: "Dark mode" }
            }
            Text { color: Color::SecondaryText, "Version {version} ({build})" }
        }
    }
}
