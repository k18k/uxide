//! Step 20: the colors and the font of the whole app.

use uxide::prelude::*;

use super::s12;

#[component]
pub fn App() -> impl IntoView {
    set_theme(Theme::new().color(Color::Accent, 0xC2410C, 0xFB923C).font("Inter"));
    uxide::on_cleanup(|| {
        set_theme(Theme::new());
        set_theme_mode(Mode::System);
    });
    s12::show()
}

pub fn show() -> impl IntoView {
    ux! { App {} }
}
