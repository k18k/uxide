//! Step 21: the same app with a look of its own. hot.py saves it line by line while the app runs, and the phones on
//! the page change with each: these are the lines that the page marks.

use uxide::prelude::*;
use uxide::rpc::query;

use super::s10::api::{self, todos::Todo};

const PINK: Color = Color::hex(0xFF4D8D);
const SUN: Color = Color::hex(0xFF9A3D);
const MINT: Color = Color::hex(0x3DF5C4);
const NIGHT: Color = Color::hex(0x0D0822);
const VIOLET: Color = Color::hex(0x35157E);

/// Which todos are done, by their id.
pub type Done = Signal<Vec<u32>>;

#[component]
fn Card(children: Children) -> impl IntoView {
    ux! {
        View {
            background: Color::Surface,
            corner_radius: 26,
            shadow: 14,
            border: 1.5,
            border_color: Color::Accent.alpha(0.4),
            appear: Appear::Rise,
            animate: 400,
            {children}
        }
    }
}

#[component]
pub fn Task(todo: Todo, done: Done, children: Children) -> impl IntoView {
    let Todo { id, title, .. } = todo;
    let is_done = move || done.get().contains(&id);
    let toggle = move || {
        done.update(|all| match all.contains(&id) {
            true => all.retain(|other| *other != id),
            false => all.push(id),
        })
    };
    ux! {
        Card {
            Row {
                on_click: toggle,
                padding: 18,
                gap: 14,
                align: Align::Center,
                Check { done, id }
                Text {
                    grow: 1,
                    font_size: 18,
                    weight: Weight::Semibold,
                    opacity: move || if is_done() { 0.45 } else { 1.0 },
                    animate: 300,
                    "{title}"
                }
                {children}
            }
        }
    }
}

#[component]
fn Tagged(todo: Todo, done: Done) -> impl IntoView {
    let (tag, color) = match todo.id % 3 {
        1 => ("Home", SUN),
        2 => ("Call", MINT),
        _ => ("Work", PINK),
    };
    ux! {
        Task {
            todo,
            done,
            View {
                padding_x: 12,
                padding_y: 6,
                corner_radius: 14,
                background: color.alpha(0.18),
                Text { font_size: 13, weight: Weight::Semibold, color: color, "{tag}" }
            }
        }
    }
}

#[component]
fn Check(done: Done, id: u32) -> impl IntoView {
    let is_done = move || done.get().contains(&id);
    ux! {
        View {
            width: 34,
            height: 34,
            corner_radius: 17,
            align: Align::Center,
            justify: Justify::Center,
            border: 2,
            border_color: move || if is_done() { Color::Clear } else { Color::Accent },
            background: move || {
                if is_done() {
                    Fill::from(Gradient::diagonal([MINT, Color::hex(0x1FA2FF)]))
                } else {
                    Fill::from(Color::Clear)
                }
            },
            Icon {
                path: icons::CHECK,
                size: 20,
                stroke: 3,
                color: NIGHT,
                scale: move || if is_done() { 1.0 } else { 0.0 },
                animate: 260,
            }
        }
    }
}

/// The way ahead: a bar that grows.
#[component]
fn Progress(todos: Signal<Vec<Todo>>, done: Done) -> impl IntoView {
    let all = move || todos.with(Vec::len);
    let share = move || done.get().len() as f64 / all().max(1) as f64;
    ux! {
        Card {
            View {
                background: Gradient::diagonal([PINK, SUN]),
                padding: 22,
                gap: 16,
                corner_radius: 26,
                Row {
                    align: Align::Center,
                    View {
                        grow: 1,
                        gap: 2,
                        Text { font_size: 15, weight: Weight::Semibold, color: Color::Text.alpha(0.8), "Today" }
                        Text { font_size: 30, bold: true, text: move || format!("{} of {} done", done.get().len(), all()) }
                    }
                    View {
                        width: 58,
                        height: 58,
                        corner_radius: 29,
                        align: Align::Center,
                        justify: Justify::Center,
                        background: Color::Text.alpha(0.14),
                        Text { font_size: 17, bold: true, text: move || format!("{:.0}%", share() * 100.0) }
                    }
                }
                View {
                    height: 12,
                    corner_radius: 6,
                    background: Color::Text.alpha(0.2),
                    align: Align::Start,
                    View {
                        height: 12,
                        corner_radius: 6,
                        // The screen without what is around the bar.
                        width: move || 12.0 + (window_size().width - 99.0) * share(),
                        background: Color::Text,
                        animate: 420,
                    }
                }
            }
        }
    }
}

/// Everything but the rows, which step 25 makes its own.
#[component]
pub fn Screen(todos: Signal<Vec<Todo>>, done: Done, children: Children) -> impl IntoView {
    // Everything is done: the icons turn once.
    let is_all = memo(move || todos.with(Vec::len) == done.get().len());
    set_theme_mode(Mode::Dark);
    set_theme(
        Theme::new()
            // In light mode, and in dark mode.
            .color(Color::Background, 0xFFFFFF, 0x0D0822)
            .color(Color::Surface, 0xF2F2F7, 0x241650)
            .color(Color::Accent, 0xFF4D8D, 0xFF4D8D),
    );
    uxide::on_cleanup(|| {
        set_theme(Theme::new());
        set_theme_mode(Mode::System);
    });
    ux! {
        Stack {
            hide_header: true,
            View {
                background: Gradient::vertical([NIGHT, VIOLET, NIGHT]),
                grow: 1,
                View {
                    grow: 1,
                    padding: 20,
                    gap: 16,
                    Row {
                        align: Align::Center,
                        View {
                            grow: 1,
                            Text { font_size: 16, color: Color::Text.alpha(0.6), "Good morning" }
                            Text { font_size: 36, bold: true, "Ada" }
                        }
                        View {
                            width: 54,
                            height: 54,
                            corner_radius: 27,
                            align: Align::Center,
                            justify: Justify::Center,
                            background: Color::Accent,
                            Text { font_size: 22, bold: true, color: Color::WHITE, "A" }
                        }
                    }
                    Progress { todos, done }
                    Row {
                        gap: 14,
                        Tile { icon: icons::STAR, color: SUN, number: "12 days", text: "in a row", turns: is_all }
                        Tile { icon: icons::CLOCK, color: MINT, number: "48 min", text: "of focus", turns: is_all }
                    }
                    {children}
                    View { grow: 1 }
                    AddBar { todos }
                }
            }
        }
    }
}

#[component]
fn Tile(
    icon: &'static str,
    color: Color,
    number: &'static str,
    text: &'static str,
    turns: Signal<bool>,
) -> impl IntoView {
    ux! {
           View {
               grow: 1,
               Card {
                   Row {
                       padding: 14,
                       gap: 12,
                       align: Align::Center,
                       Icon {
    path: icon, size: 26, color: color,
    rotate: move || if turns.get() { 360 } else { 0 }, scale: move || if turns.get() { 1.25 } else { 1.0 }, animate: 700 }
                       View {
                           Text { font_size: 17, bold: true, "{number}" }
                           Text { font_size: 13, color: Color::Text.alpha(0.55), "{text}" }
                       }
                   }
               }
           }
       }
}

#[component]
fn AddBar(todos: Signal<Vec<Todo>>) -> impl IntoView {
    ux! {
           Card {
               Row {
                   padding: 7,
                   padding_start: 20,
                   align: Align::Center,
                   Text { grow: 1, font_size: 17, color: Color::Text.alpha(0.5), "What is next?" }
                   View {
                       width: 44,
                       height: 44,
                       corner_radius: 22,
                       align: Align::Center,
                       justify: Justify::Center,
                       background: Color::Accent,
                       label: "Add",
                       on_click: move || {
    todos.update(|all| all.push(Todo { id: 4, title: "Water plants".into() }))
    },
                       Icon { path: icons::PLUS, size: 24, stroke: 3, color: Color::WHITE }
                   }
               }
           }
       }
}

#[component]
fn Board(todos: Signal<Vec<Todo>>) -> impl IntoView {
    let done: Done = signal(vec![]);
    ux! {
        Screen {
            todos,
            done,
            for todo in todos.get() {
                key: todo.id,
                Tagged { todo, done }
            }
        }
    }
}

#[component]
pub fn App() -> impl IntoView {
    let all = query(api::todos::list);
    ux! {
        match all.get() {
            Load::Ready(all) => { Board { todos: signal(all) } }
            _ => { View { grow: 1 } }
        }
    }
}

pub fn show() -> impl IntoView {
    ux! { App {} }
}
