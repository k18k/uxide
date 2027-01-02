//! Step 12: tabs.

use uxide::prelude::*;

use super::s11::Todos;

#[component]
pub fn App() -> impl IntoView {
    ux! {
        Tabs {
            Tab {
                title: "Todos",
                icon: icons::LIST,
                Stack { title: "Todos", Todos {} }
            }
            Tab {
                title: "Settings",
                icon: icons::SETTINGS,
                Stack { title: "Settings", Settings {} }
            }
        }
    }
}

#[component]
pub fn Settings() -> impl IntoView {
    ux! { View { padding: 16, Text { "Nothing to set yet" } } }
}

pub fn show() -> impl IntoView {
    ux! { App {} }
}
