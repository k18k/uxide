//! Components for some targets, on the one that this is compiled for. In a build for one with a window
//! this checks the rule too: there `Pocket` is not a view at all.

use uxide::prelude::*;

#[component(gtk, windows)]
fn Desk() -> impl IntoView {
    ux! { Text { "Desk" } }
}

#[component(not(gtk, windows))]
fn Pocket(title: String) -> impl IntoView {
    ux! { Text { text: title } }
}

#[component(ios)]
fn Phone() -> impl IntoView {
    ux! { Text { "Phone" } }
}

#[component]
fn App() -> impl IntoView {
    ux! {
        View {
            Desk {} else { View { Pocket { title: "Pocket" } } }
            Pocket { title: "First" } else { Desk {} }
            Phone {} else { Pocket { title: "Second" } else { Desk {} } }
            Phone {} else {}
        }
    }
}

#[test]
fn else_is_there_only_where_the_component_does_not_fit() {
    let has_a_name = cfg!(any(uxide_gtk, uxide_windows));
    // Without a target, as in every other test, all of them are there.
    let expected: &[&str] = if has_a_name { &["Desk", "Desk", "Desk"] } else { &["Desk", "First", "Phone", "Phone"] };
    assert_eq!(uxide::headless::Headless::mount(App).texts(), expected);
}
