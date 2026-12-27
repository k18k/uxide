//! The screens of `examples/tour`, each patchable. Its tabs and title bars stay native, and
//! so does its slider, which has code of its own for each platform.

#![allow(dead_code)]

include!(concat!(env!("OUT_DIR"), "/screens.rs"));

/// The native part. The screens come from the package `tour` if it is installed.
pub fn shell() -> impl IntoView {
    set_theme(Theme::new().color(Color::Accent, 0xC2410C, 0xFB923C));
    ux! {
        Tabs {
            Tab { title: "Posts", icon: icons::LIST, Stack { title: "Posts", { Posts() } } }
            Tab { title: "Account", icon: icons::USER, Stack { title: "Account", { Account() } } }
            Tab { title: "Counter", icon: icons::PLUS, Stack { title: "Counter", { Counter() } } }
        }
    }
}
