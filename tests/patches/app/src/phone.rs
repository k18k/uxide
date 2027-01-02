//! Modules that only phones have, and other things that go another way in a browser: a
//! package is WebAssembly, too, and must not take itself for one.

use uxide::contacts::Contacts;
use uxide::prelude::*;
use uxide::{PickedFile, ask_for_review, open_store, pick_file};

fn add_up(job: &Job<u32>, numbers: Vec<u32>) -> u32 {
    let mut sum = 0;
    for number in numbers {
        sum += number;
        job.report(sum);
    }
    sum
}

#[component(patchable = "app")]
pub fn Phone() -> impl IntoView {
    let said = signal(Vec::<String>::new());
    let say = move |text: String| said.update(|said| said.push(text));
    let read = move |file: PickedFile| {
        file.read(move |bytes| say(format!("file: {:?}", bytes.map(String::from_utf8))));
    };
    ux! {
        View {
            Text { text: move || said.get().join("\n") }
            Button { on_click: move || say(format!("asked: {}", ask_for_review())), "Rate" }
            Button { on_click: open_store, "Store" }
            Button {
                on_click: move || Contacts::pick_phone().or(|| None).then(move |picked| say(format!("contact: {}", picked.is_some()))),
                "Contact"
            }
            Button {
                on_click: async move || {
                    let rows = Database::run("shop.db", vec![Sql::new("SELECT 1")]).or(|| Err("none".into())).await;
                    say(format!("rows: {:?}", rows.map(|rows| rows.len())));
                },
                "Database"
            }
            Button {
                on_click: move || Notification::new("tea", "Tea", "It is ready").after(60).show(),
                "Remind"
            }
            Button { on_click: move || pick_file(read), "File" }
            Button {
                on_click: async move || {
                    let sum = background_job(add_up, vec![1, 2, 3]).on_report(move |sum| say(format!("so far {sum}"))).await;
                    say(format!("sum: {sum:?}"));
                },
                "Add up"
            }
        }
    }
}
