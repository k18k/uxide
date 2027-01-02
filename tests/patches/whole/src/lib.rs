//! An app that says nothing about packages: its tabs, its title bars and its addresses. The
//! tests run it compiled, and as one package like `uxide run --preview` makes it.

use uxide::prelude::*;

#[derive(Route)]
pub enum Page {
    #[route("/")]
    Orders,
    #[route("/orders/{id}")]
    Order { id: u32 },
    #[route("/settings?name={name}")]
    Settings { name: Option<String> },
}

#[component]
fn Orders(changes: Signal<u32>) -> impl IntoView {
    let visits = signal(0);
    on_return(move || visits.update(|visits| *visits += 1));
    header_action(icons::PLUS, "New", move || changes.update(|changes| *changes += 1));
    ux! {
        View {
            Text { "Orders, back {visits} times" }
            Button { on_click: || go(Page::Order { id: 7 }), "Seven" }
            Button { on_click: || push("Help", || ux! { Text { "No address" } }), "Help" }
            Button { on_click: || sheet(|| ux! { Button { on_click: dismiss, "Close it" } }), "A sheet" }
        }
    }
}

#[component]
fn Order(id: u32) -> impl IntoView {
    let count = signal(1);
    set_title(move || format!("Order {id}, {count} pieces"));
    ux! {
        View {
            Text { "Order {id}" }
            Button { on_click: move || count.update(|count| *count += 1), "One more" }
            Button { on_click: move || go(Page::Order { id: id + 1 }), "The next one" }
            Button { on_click: || go(Page::Settings { name: Some("Ada".into()) }), "To the settings" }
        }
    }
}

#[component]
pub fn App() -> impl IntoView {
    let (tab, changes) = (signal(0_usize), signal(0_u32));
    let name = signal(String::new());
    routes(
        move || if tab.get() == 0 { Page::Orders } else { Page::Settings { name: None } },
        move |page| match page {
            Page::Orders => tab.set(0),
            Page::Order { id } => {
                tab.set(0);
                push("An order", move || ux! { Order { id: id } });
            }
            Page::Settings { name: new } => {
                tab.set(1);
                name.set(new.unwrap_or_default());
            }
        },
    );
    ux! {
        Tabs {
            selected: tab,
            Tab {
                title: "Orders",
                icon: icons::LIST,
                badge: move || if changes.get() == 0 { String::new() } else { changes.get().to_string() },
                Stack { title: "All orders", Orders { changes: changes } }
            }
            Tab { title: "Settings", icon: icons::USER,
                Stack {
                    title: move || format!("Settings of {}", if name.get().is_empty() { "nobody".into() } else { name.get() }),
                    hide_header: false,
                    TextInput { value: name, placeholder: "Name" }
                    Text { text: if cfg!(feature = "changed") { "The new code" } else { "The old code" } }
                    Text { text: || format!("At {}", uxide::address()) }
                    Text { text: || env("GREETING").unwrap_or("no greeting".into()) }
                    Image { source: asset("logo.png"), alt: "Logo" }
                    { Native::new("Dial").swift("Dial").kotlin("modules.Dial") }
                }
            }
        }
    }
}

#[uxide::main(ios, android, web)]
fn main() {
    uxide::launch(App);
}
