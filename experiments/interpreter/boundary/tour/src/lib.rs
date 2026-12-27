//! The screens of `examples/tour`, unchanged, as a package. Its tabs and title bars stay
//! native.

#![allow(dead_code)]

include!(concat!(env!("OUT_DIR"), "/screens.rs"));

package::patchable!(
    "Posts" => |_| Posts().into_view(),
    "Account" => |_| Account().into_view(),
    "Counter" => |_| Counter().into_view(),
);

/// The native part, with the screens that it is given.
pub fn shell(screen: impl Fn(&'static str) -> uxide::Node + 'static) -> impl IntoView {
    set_theme(Theme::new().color(Color::Accent, 0xC2410C, 0xFB923C));
    ux! {
        Tabs {
            Tab { title: "Posts", icon: icons::LIST, Stack { title: "Posts", { screen("Posts") } } }
            Tab { title: "Account", icon: icons::USER, Stack { title: "Account", { screen("Account") } } }
            Tab { title: "Counter", icon: icons::PLUS, Stack { title: "Counter", { screen("Counter") } } }
        }
    }
}

/// The same screens, compiled in.
pub fn compiled(screen: &'static str) -> uxide::Node {
    match screen {
        "Posts" => Posts().into_view(),
        "Account" => Account().into_view(),
        _ => Counter().into_view(),
    }
}
