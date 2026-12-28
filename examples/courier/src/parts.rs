//! Small elements that several areas use.

use uxide::prelude::*;

use crate::desk::{Pairs, next_id};
use crate::model::Pair;

pub const MONO: &str = "monospace";

/// The color of a method, as documentation often has it.
pub fn method_color(method: &str) -> Color {
    match method {
        "GET" | "HEAD" | "OPTIONS" => Color::Success,
        "DELETE" => Color::Danger,
        "POST" => Color::Accent,
        _ => Color::Warning,
    }
}

/// Rows of names and values. There is always an empty one at the end.
#[component]
pub fn PairTable(pairs: Pairs, name: &'static str, value: &'static str) -> impl IntoView {
    ux! {
        View {
            gap: 6,
            // Only the numbers: a row whose own pair changes stays, with the cursor in it.
            for id in pairs.with(|all| all.iter().map(|(id, _)| *id).collect::<Vec<_>>()) {
                key: id,
                PairRow { id: id, pairs: pairs, name_hint: name, value_hint: value }
            }
        }
    }
}

#[component]
fn PairRow(id: u64, pairs: Pairs, name_hint: &'static str, value_hint: &'static str) -> impl IntoView {
    let pair = pairs.with_untracked(|all| all.iter().find(|(own, _)| *own == id).map(|(_, pair)| pair.clone()));
    let pair = pair.unwrap_or_default();
    let (on, name, value) = (signal(pair.on), signal(pair.name), signal(pair.value));
    effect(move || {
        let pair = Pair { on: on.get(), name: name.get(), value: value.get() };
        let is_changed = pairs.with_untracked(|all| all.iter().any(|(own, before)| *own == id && *before != pair));
        if !is_changed {
            return;
        }
        pairs.update(|all| {
            if let Some((_, own)) = all.iter_mut().find(|(own, _)| *own == id) {
                *own = pair;
            }
            // Somebody has begun to write into the empty one.
            if all.last().is_none_or(|(_, last)| !last.name.is_empty() || !last.value.is_empty()) {
                all.push((next_id(), Pair { on: true, ..Pair::default() }));
            }
        });
    });
    let is_last = move || pairs.with(|all| all.last().is_some_and(|(last, _)| *last == id));
    let remove = move || pairs.update(|all| all.retain(|(own, _)| *own != id));
    ux! {
        Row {
            gap: 8,
            align: Align::Center,
            Checkbox { value: on, label: "Send it", disabled: is_last }
            View { grow: 1, TextInput { value: name, placeholder: name_hint, plain: true, font: MONO } }
            View { grow: 2, TextInput { value: value, placeholder: value_hint, plain: true, font: MONO } }
            View {
                opacity: move || if is_last() { 0.0 } else { 1.0 },
                IconButton { icon: icons::CLOSE, label: "Remove", on_click: remove }
            }
        }
    }
}
