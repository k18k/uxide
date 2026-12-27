//! A screen that shares with the rest of the app what the server and the user have said.

use uxide::prelude::*;
use uxide::{
    Orientation, Query, clear_cache, http, keep_screen_on, keep_splash_while, lock_orientation, on_return, on_screen,
};

/// The orders of this part of the app. Both have keys that begin with `orders`.
fn orders(who: &'static str) -> Query<Vec<String>> {
    query(format!("orders-{who}"), move || Request::get(format!("/orders/{who}")))
}

fn shown(orders: Query<Vec<String>>) -> String {
    match orders.get() {
        Load::Ready(orders) => orders.join(", "),
        Load::Failed(error) => error,
        Load::Loading => "…".into(),
    }
}

#[patch::component(patchable = "app")]
pub fn Orders() -> impl IntoView {
    let own = orders("patched");
    let (returns, seen) = (signal(0), signal(Vec::<String>::new()));
    let (is_on, is_turned) = (signal(false), signal(false));
    let keys = signal(String::new());
    on_return(move || returns.update(|returns| *returns += 1));
    on_screen(move |visit| {
        seen.update(|seen| seen.push(format!("{}{}", visit.name(), if visit.is_return() { " again" } else { "" })));
    });
    keep_screen_on(is_on);
    keep_splash_while(move || matches!(own.get(), Load::Loading));
    shortcut("Ctrl+K", "Search", move || keys.update(|keys| keys.push('K')));
    ux! {
        View {
            Text { text: move || format!("Patched: {}", shown(own)) }
            Text { text: move || format!("Returned {returns}, seen {}", seen.get().join(" > ")) }
            Text { "Patched keys: {keys}" }
            Text { text: move || if flag("beta", false) { "Patched beta" } else { "Patched plain" } }
            Text { text: move || format!("Patched camera: {:?}", Permission::Camera.access()) }
            Button { on_click: || http::set_header("Authorization", Some("Bearer from-the-patch")), "Patched sign in" }
            Button { on_click: || invalidate("orders"), "Patched reload" }
            Button { on_click: clear_cache, "Patched sign out" }
            Button { on_click: || Permission::Camera.ask(|_| {}), "Patched camera" }
            Button { on_click: move || is_on.update(|is_on| *is_on = !*is_on), "Patched awake" }
            Button { on_click: move || is_turned.update(|is_turned| *is_turned = !*is_turned), "Patched turn" }
            Button { on_click: || push("Patched details", || ux! { Text { "Patched details" } }), "Patched open" }
            if is_turned { Turned {} }
        }
    }
}

#[component]
fn Turned() -> impl IntoView {
    lock_orientation(Orientation::Landscape);
    ux! { Text { "Patched and turned" } }
}

/// The same behind a tab that is not open at first.
#[component]
pub fn HiddenApp(grows: bool) -> impl IntoView {
    http::set_base_url("https://shop.example.com");
    let field = signal(String::new());
    ux! {
        Tabs {
            Tab { title: "First", Text { "First" } Button { on_click: || invalidate("orders"), "Reload" } }
            Tab { title: "Second", Stack { title: "Second", { Orders() } if grows { Growing { field } } } }
        }
    }
}

/// Changes by itself, whether somebody sees it or not.
#[patch::component(patchable = "app")]
pub fn Growing(field: Signal<String>) -> impl IntoView {
    let (count, on) = (signal(1_u32), signal(false));
    every(100, move || {
        count.update(|count| *count += 1);
        on.set(count.get_untracked() % 2 == 0);
        field.set(format!("typed {count}"));
    });
    ux! {
        View {
            Text { "Count {count}" }
            for row in 0..count.get() { key: row, Text { text: move || format!("Row {row} of {}", count.get()) } }
            for row in 0..count.get() { Text { "Plain {row}" } }
            if on { Text { "Even {count}" } } else { Text { "Odd {count}" } }
            TextInput { value: field, placeholder: "Field" }
            Text { "{field}" }
            Switch { value: on, label: "Even" }
        }
    }
}

/// Never comes from a package.
#[component]
pub fn SharedApp() -> impl IntoView {
    http::set_base_url("https://shop.example.com");
    let own = orders("native");
    let (is_on, returns, keys) = (signal(false), signal(0), signal(String::new()));
    keep_screen_on(is_on);
    on_return(move || returns.update(|returns| *returns += 1));
    shortcut("Ctrl+J", "Jump", move || keys.update(|keys| keys.push('J')));
    ux! {
        Stack { title: "Shared",
            View {
                Text { text: move || format!("Native: {}", shown(own)) }
                Text { "Native returned {returns}, keys: {keys}" }
                Text { text: move || format!("Native camera: {:?}", Permission::Camera.access()) }
                Button { on_click: || http::set_header("Authorization", Some("Bearer from-the-app")), "Native sign in" }
                Button { on_click: || invalidate("orders"), "Native reload" }
                Button { on_click: || load_flags("https://shop.example.com/flags.json"), "Native flags" }
                Button { on_click: move || is_on.update(|is_on| *is_on = !*is_on), "Native awake" }
                Button { on_click: || push("Native details", || ux! { Text { "Native details" } }), "Native open" }
                Button { on_click: || sheet(|| ux! { Button { on_click: dismiss, "Close" } }), "Native sheet" }
                { Orders() }
            }
        }
    }
}
