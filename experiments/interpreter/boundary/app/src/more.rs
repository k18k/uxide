//! What the counter and the tour do not use.

use uxide::prelude::*;
use uxide::{header_action, on_cleanup, set_title};

#[native_module(ios, android, web)]
trait Steps {
    fn counted() -> Events<u32>;
}

/// A row with a state of its own, which shows whether it is still the same one.
#[component]
fn Task(name: String) -> impl IntoView {
    let done = signal(false);
    ux! {
        Row {
            Text { "{name}" }
            Button { on_click: move || done.set(true), text: { let name = name.clone(); move || format!("{} {name}", if done.get() { "Did" } else { "Do" }) } }
        }
    }
}

#[component]
fn Counting(steps: Signal<u32>) -> impl IntoView {
    Steps::counted().or_nothing().each(move |now| steps.set(now));
    ux! { Text { "{steps} steps" } }
}

#[component]
fn Detail(tasks: Signal<Vec<String>>) -> impl IntoView {
    set_title(move || format!("{} tasks", tasks.with(Vec::len)));
    header_action(icons::PLUS, "New", move || tasks.update(|tasks| tasks.push("From the bar".into())));
    if_many(tasks);
    ux! { View { Text { "Detail" } Button { on_click: pop, "Leave" } } }
}

/// A button in the bar that comes and goes.
fn if_many(tasks: Signal<Vec<String>>) {
    let many = memo(move || tasks.with(Vec::len) > 3);
    let shown = std::cell::RefCell::new(None);
    let context = uxide::Context::current();
    effect(move || {
        drop(shown.take());
        if many.get() {
            let add = || header_action(None, "Clear", move || tasks.set(Vec::new())).leading().destructive();
            shown.replace(Some(uxide::Scope::run(|| context.run(add))));
        }
    });
}

#[patch::component(patchable = "app")]
pub fn More() -> impl IntoView {
    let tasks = signal(vec!["Tea".to_string(), "Bread".into(), "Milk".into()]);
    let said = signal(String::new());
    let counting = signal(false);
    let steps = signal(0_u32);
    let is_busy = signal(false);
    let name = signal(String::new());
    let (field, scroll) = (focus_handle(), scroll_handle());
    let say = move |text: String| said.set(text);
    on_cleanup(|| storage::set("more", "gone"));
    let ask = move || {
        let sheet = Sheet::open(move || ux! { View { padding: 40, Button { on_click: dismiss, "Enough" } } });
        sheet.on_dismiss(move |by| say(format!("closed {by:?}")));
    };
    ux! {
        ScrollView {
            scroll: scroll, refreshing: is_busy, on_refresh: move || is_busy.set(true),
            Text { selectable: true, line_height: 20, "Said: {said}" }
            Text { text: move || format!("{} x {}", window_size().width, window_size().height) }
            if wide() { Text { "Wide" } }
            for task in tasks.get() { key: task.clone(), Task { name: task } }
            Button { on_click: move || tasks.update(|tasks| tasks.reverse()), "Turn around" }
            Button { on_click: move || tasks.update(|tasks| { tasks.remove(0); }), "Drop the first" }
            Button { on_click: move || tasks.update(|tasks| tasks.insert(1, "Jam".into())), "Add jam" }
            View {
                label: "Card", on_long_press: move || say("held".into()),
                on_drag: move |drag: Drag| say(format!("{} {} {}", drag.x, drag.y, drag.done)),
                on_pinch: move |pinch: Pinch| say(format!("{} times", pinch.scale)),
                Text { "Drag me" }
            }
            View { disabled: is_busy, opacity: 0.5, on_click: move || say("tapped".into()), Text { "Tap me" } }
            Layers { corner_radius_top: 8, border_bottom: 1, border_color: Color::Accent, Text { rotate: 5, selected: is_busy, "Layer" } }
            Button { on_click: move || is_busy.set(false), "Ready" }
            Button { on_click: move || counting.update(|counting| *counting = !*counting), "Count" }
            if counting { Counting { steps } }
            TextInput { value: name, placeholder: "Name", focus: field, on_blur: move || say(format!("left {}", name.get())) }
            Button { on_click: move || field.take(), "Write" }
            Button { on_click: move || scroll.to_end(), "Down" }
            Button { on_click: move || push("Tasks", move || ux! { Detail { tasks } }), "Open" }
            Button { on_click: async move || { next_frame().await; say("a frame later".into()) }, "Next frame" }
            Button { on_click: move || share("Hello"), "Share" }
            View { disabled: true, Text { "Never" } }
            Button { on_click: ask, "Ask" }
            List {
                count: move || tasks.with(Vec::len), columns: 2,
                row: move |index: Signal<usize>| ux! { Text { text: move || format!("#{}", index.get()) } },
                on_select: move |index: usize| say(format!("chose {index}")),
            }
        }
    }
}
