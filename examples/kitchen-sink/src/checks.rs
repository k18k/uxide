//! The cards, and what people have said on them.

use std::collections::BTreeMap;

use uxide::prelude::*;
use uxv::Uxv;

/// What somebody has said about a card. One that nobody has touched has none.
#[derive(Debug, Clone, Default, PartialEq, Uxv)]
pub struct Answer {
    pub works: Option<bool>,
    pub comment: String,
}

/// By the names in the table.
pub type Answers = Signal<BTreeMap<String, Answer>>;

const KEY: &str = "answers";

pub fn answers() -> Answers {
    let answers: Answers = signal(storage::get_json(KEY).unwrap_or_default());
    effect(move || storage::set_json(KEY, &answers.get()));
    answers
}

/// Only what somebody has tried or commented on.
pub fn report(device: &str, answers: &BTreeMap<String, Answer>) -> String {
    let lines = answers.iter().map(|(row, Answer { works, comment })| {
        let said = match works {
            Some(true) => "works",
            Some(false) => "DOES NOT WORK",
            None => "only a comment",
        };
        // A comment of several lines stays under its name.
        let comment = comment.trim().replace('\n', "\n  ");
        let comment = if comment.is_empty() { comment } else { format!("\n  {comment}") };
        format!("- {row}: {said}{comment}\n")
    });
    let lines: String = lines.collect();
    let build = if cfg!(debug_assertions) { ", a debug build" } else { "" };
    let lines = if lines.is_empty() { "Nothing was tried yet.\n".into() } else { lines };
    format!("Uxide {}{build} on {device}\n{lines}", env!("CARGO_PKG_VERSION"))
}

/// `row` is a name in docs/support.toml.
#[component]
pub fn Card(row: &'static str, how: &'static str, children: Children) -> impl IntoView {
    let answers = use_context::<Answers>();
    let change = move |change: &dyn Fn(&mut Answer)| {
        answers.update(|all| {
            let mut own = all.remove(row).unwrap_or_default();
            change(&mut own);
            if own != Answer::default() {
                all.insert(row.into(), own);
            }
        })
    };
    // A second tap on the same answer takes it back.
    let say = move |works: bool| change(&|own| own.works = Some(works).filter(|new| own.works != Some(*new)));
    let said = move |works: bool| answers.with(|all| all.get(row).and_then(|own| own.works) == Some(works));
    let name = row.replace('`', "");

    let before = answers.with_untracked(|all| all.get(row).map(|own| own.comment.clone()).unwrap_or_default());
    let (writes, comment) = (signal(!before.is_empty()), signal(before));
    effect(move || {
        let text = comment.get();
        uxide::untrack(|| change(&|own| own.comment = text.clone()));
    });
    let field = format!("Comment on {name}");
    ux! {
        View {
            padding: 16,
            gap: 12,
            background: Color::Surface,
            corner_radius: 14,
            Text { bold: true, text: name.clone() }
            Text { font_size: 14, color: Color::SecondaryText, text: how }
            { children }
            Row {
                gap: 8,
                wrap: true,
                Choice {
                    text: "Works",
                    label: format!("{name}: works"),
                    chosen: memo(move || said(true)),
                    color: Color::Success,
                    on_press: move || say(true),
                }
                Choice {
                    text: "Does not work",
                    label: format!("{name}: does not work"),
                    chosen: memo(move || said(false)),
                    color: Color::Danger,
                    on_press: move || say(false),
                }
                Choice {
                    text: "Comment",
                    label: format!("{name}: comment"),
                    chosen: memo(move || !comment.get().trim().is_empty()),
                    color: Color::Accent,
                    on_press: move || writes.update(|writes| *writes = !*writes),
                }
            }
            if writes.get() {
                TextInput {
                    value: comment,
                    multiline: true,
                    max_lines: 6,
                    placeholder: "What did you see?",
                    label: field.clone(),
                }
            }
        }
    }
}

#[component]
fn Choice(text: &'static str, label: String, chosen: Signal<bool>, color: Color, on_press: Handler) -> impl IntoView {
    ux! {
        View {
            padding_x: 12,
            padding_y: 6,
            corner_radius: 15,
            border: 1,
            border_color: move || if chosen.get() { color } else { Color::Separator },
            background: move || if chosen.get() { color.alpha(0.18) } else { Color::Clear },
            selected: chosen,
            label: label,
            on_click: move || on_press.run(),
            Text { font_size: 14, text: text }
        }
    }
}

/// In place of what this platform does not have.
#[component]
pub fn Absent() -> impl IntoView {
    ux! { Text { color: Color::SecondaryText, "Not on this platform." } }
}

/// The line on a card that says what came of it.
#[component]
pub fn Said(text: Signal<String>) -> impl IntoView {
    ux! { if !text.get().is_empty() { Text { selectable: true, text: text } } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_has_only_what_somebody_said() {
        let answer = |works, comment: &str| Answer { works, comment: comment.into() };
        let all = [
            ("`List`", answer(Some(true), "")),
            ("`Video`", answer(Some(false), "No sound\nwith headphones ")),
            ("`haptic`", answer(None, "Too short?")),
        ];
        let all = all.into_iter().map(|(row, answer)| (row.to_string(), answer)).collect();
        let text = report("a phone", &all);
        let lines = text.split_once('\n').expect("a first line").1;
        assert_eq!(
            lines,
            "- `List`: works\n- `Video`: DOES NOT WORK\n  No sound\n  with headphones\n- `haptic`: only a comment\n  Too short?\n"
        );
        assert!(report("a phone", &BTreeMap::new()).ends_with("Nothing was tried yet.\n"));
    }
}
