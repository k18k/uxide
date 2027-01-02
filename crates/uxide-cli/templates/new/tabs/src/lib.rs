//! Two tabs, each with screens of its own.

use uxide::prelude::*;

mod home;
mod settings;

use home::{Details, Home};
use settings::Settings;

/// The screens that have an address: for links, and for the address bar of a
/// browser.
#[derive(Route)]
pub enum Page {
    #[route("/")]
    Home,
    #[route("/items/{id}")]
    Item { id: u32 },
    #[route("/settings")]
    Settings,
}

#[component]
fn App() -> impl IntoView {
    settings::restore();
    let tab = signal(0_usize);
    routes(
        move || if tab.get() == 0 { Page::Home } else { Page::Settings },
        move |page| match page {
            Page::Home => tab.set(0),
            Page::Item { id } => {
                tab.set(0);
                push("Details", move || ux! { Details { id: id } });
            }
            Page::Settings => tab.set(1),
        },
    );
    ux! {
        Tabs {
            selected: tab,
            Tab { title: "Home", icon: icons::HOME, Stack { title: "{{name}}", Home {} } }
            Tab { title: "Settings", icon: icons::SETTINGS, Stack { title: "Settings", Settings {} } }
        }
    }
}

#[uxide::main(ios, android, web)]
fn main() {
    uxide::launch(App);
}

// Without a device: cargo test. On real views: uxide test ios android web
#[uxide::tests]
mod tests {
    use uxide::testing::Driver;

    async fn a_row_opens_its_details(app: Driver) {
        app.tap("Item 2").await;
        app.see("This is item 2").await;
    }

    async fn the_settings_are_in_the_second_tab(app: Driver) {
        app.tap("Settings").await;
        app.see("Dark mode").await;
    }
}
