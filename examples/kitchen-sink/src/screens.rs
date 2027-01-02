//! Lists, screens on top of each other, and what belongs to the app as a whole.

use uxide::prelude::*;

use crate::checks::{Absent, Card};
use crate::{Page, go};

pub const ROWS: &[&str] = &[
    "`List`",
    "`Separators::Inset`",
    "`Tabs`, `Tab`, `Stack`",
    "Screens, sheets, dialogs, `routes`",
    "Links that open the app",
    "`window_title`, `before_close`",
    "`keep_splash_while`",
    "Languages, from right to left too",
    "`format`: numbers, amounts, dates",
];

/// Long enough to see that the picture of the start stays, and does not flash.
pub fn hold_the_splash() {
    let busy = signal(true);
    after(600, move || busy.set(false));
    keep_splash_while(move || busy.get());
}

#[component]
pub fn Screens() -> impl IntoView {
    let answer = signal(String::from("no answer"));
    ux! {
        Card {
            row: ROWS[0],
            how: "Ten thousand rows that never stutter. Swipe one to the side, drag one to another place, pull down at the top.",
            Button { on_click: || push("Rows", LongList), "Open the list" }
        }
        Card {
            row: ROWS[1],
            how: "In the same list: the lines between the rows begin at the text, not at the edge.",
            Button { on_click: || push("Rows", LongList), "Open the list" }
        }
        Card {
            row: ROWS[2],
            how: "At the bottom of a phone, at the side of a wide window. Each tab keeps its own screens, and a swipe from the edge goes back.",
            Button { on_click: || sheet(SomeTabs), "Open tabs" }
        }
        Card {
            row: ROWS[3],
            how: "A sheet closes with a swipe, a dialog waits for an answer. The address in a browser follows.",
            Row {
                gap: 10,
                wrap: true,
                Button { on_click: || sheet(Small), "Sheet" }
                Button { on_click: || alert("Hello", "From a dialog of the system"), "Alert" }
                Button {
                    on_click: async move || {
                        let yes = Dialog::new("Delete it?")
                            .message("It is only a question.")
                            .action("Delete")
                            .destructive()
                            .await;
                        answer.set(if yes { "yes" } else { "no" }.into());
                    },
                    "Question"
                }
            }
            Text { "Answer: {answer}" }
        }
        Card {
            row: ROWS[4],
            how: "Copy the address, open it in the browser or in your notes, and tap it: this app opens with the section Device. From `uxide run web` the address of the page does it.",
            Text { selectable: true, text: LINK }
            Row {
                gap: 10,
                Button { on_click: || copy_to_clipboard(LINK), "Copy" }
                Button { on_click: || go(Page::Section { id: 4 }), "Go there from here" }
            }
        }
        Card {
            row: ROWS[5],
            how: "For computers: the title says how often you tapped, and the first click on the close button only asks.",
            Window {}
        }
        Card {
            row: ROWS[6],
            how: "Close the app and start it again: its picture stays for a moment, and no white screen flashes before the first one.",
            Text { "Seen at the start" }
        }
        Card {
            row: ROWS[7],
            how: "Only this card has texts in Polish and Arabic. Choose one of them for this app in the settings of the system, and open it again: with Arabic everything runs from right to left. \"One more\" shows that numbers have their own forms.",
            Languages {}
        }
        Card { row: ROWS[8], how: "As people write it where your device says you live.", Formats {} }
    }
}

const LINK: &str = "kitchensink://section/4";

#[component]
fn LongList() -> impl IntoView {
    let rows = signal((0..10_000).collect::<Vec<u32>>());
    let fresh = signal(false);
    let number = move |index: usize| rows.with(|rows| rows.get(index).copied().unwrap_or_default());
    ux! {
        List {
            count: move || rows.with(Vec::len),
            grow: 1,
            separators: Separators::Inset(68.0),
            row: move |index: Signal<usize>| ux! {
                Row {
                    gap: 12,
                    align: Align::Center,
                    View {
                        width: 40,
                        height: 40,
                        corner_radius: 20,
                        background: move || if number(index.get()) % 2 == 0 { Color::Accent } else { Color::Success },
                    }
                    View {
                        Text { bold: true, text: move || format!("Row {}", number(index.get())) }
                        Text { color: Color::SecondaryText, "Swipe, drag or tap" }
                    }
                }
            },
            on_select: move |index| alert("Chosen", &format!("Row {}", number(index))),
            on_swipe: ("Delete", move |index| {
                rows.update(|rows| {
                    rows.remove(index);
                })
            }),
            on_move: move |from, to| {
                rows.update(|rows| {
                    let row = rows.remove(from);
                    rows.insert(to, row);
                })
            },
            on_refresh: move || {
                fresh.set(true);
                after(1000, move || {
                    rows.set((0..10_000).collect());
                    fresh.set(false);
                });
            },
            refreshing: fresh,
        }
    }
}

#[component]
fn SomeTabs() -> impl IntoView {
    let opened = signal(0_usize);
    ux! {
        Tabs {
            selected: opened,
            Tab {
                title: "First",
                icon: icons::HOME,
                Stack {
                    title: "First",
                    action: (icons::CLOSE, "Close", dismiss),
                    View {
                        padding: 20,
                        gap: 12,
                        Text { "Go one deeper, look at the other tab, and come back: you are still there." }
                        Button { on_click: || push("Deeper", Deeper), "Deeper" }
                    }
                }
            }
            Tab {
                title: "Second",
                icon: icons::HEART,
                badge: "3",
                Stack { title: "Second", View { padding: 20, Text { "With a number on its tab" } } }
            }
        }
    }
}

#[component]
fn Deeper() -> impl IntoView {
    ux! { View { padding: 20, gap: 12, Text { "One deeper" } Button { on_click: pop, "Back" } } }
}

#[component]
fn Small() -> impl IntoView {
    ux! {
        View {
            padding: 24,
            gap: 12,
            Text { font_size: 20, bold: true, "A sheet" }
            Button { on_click: dismiss, "Close" }
        }
    }
}

#[component]
fn Window() -> impl IntoView {
    ux! { TitleBar {} else { Absent {} } }
}

#[component(gtk, windows, mac)]
fn TitleBar() -> impl IntoView {
    let (count, asked) = (signal(0), signal(false));
    window_title(move || format!("Kitchen sink ({})", count.get()));
    before_close(move || {
        if !asked.get() {
            asked.set(true);
            alert("Close it?", "Click on the close button once more.");
            return false;
        }
        true
    });
    ux! { Button { on_click: move || count.update(|count| *count += 1), "Count in the title" } }
}

#[component]
fn Languages() -> impl IntoView {
    let count = signal(2);
    ux! {
        Text { t!("greeting", name: "Ada") }
        Text { t!("messages", count: count.get()) }
        Row {
            gap: 12,
            Button { on_click: move || count.update(|count| *count = (*count + 1) % 12), "One more" }
            Button {
                on_click: || open_app_settings().or(|| alert("Not here", "The browser or the system decides.")).run(),
                "Settings of this app"
            }
        }
    }
}

#[component]
fn Formats() -> impl IntoView {
    let today = Date::today();
    let hour = timestamp() - 3_600_000.0;
    ux! {
        Text { text: format!("{} · {} · {}", format::number(1234567), format::decimal(0.5, 2), format::percent(0.256)) }
        Text { text: format!("{} · {}", format::currency(1999.9, "EUR"), format::compact(12_300)) }
        Text { text: format!("{} · {}", format::date_as(today, DateStyle::Full), format::time(Time::now())) }
        Text { text: format::ago(hour) }
    }
}
