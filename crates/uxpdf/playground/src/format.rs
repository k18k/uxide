//! `format!`: names, fields and how numbers are written.

use proc_macro2::Span;

use crate::Problem;
use crate::run::{Program, Scope};
use crate::value::Value;

impl Program {
    /// `"{day.name}: {total:.2}"`, with values for `{}` after it.
    pub fn format(
        &self,
        text: &str,
        span: Span,
        values: &[(Option<String>, Value)],
        scope: &Scope,
    ) -> Result<String, Problem> {
        let mut out = String::new();
        let mut rest = text;
        let mut next = 0;
        loop {
            let Some(at) = rest.find(['{', '}']) else {
                out += rest;
                return Ok(out);
            };
            out += &rest[..at];
            let sign = &rest[at..=at];
            rest = &rest[at + 1..];
            if let Some(after) = rest.strip_prefix(sign) {
                out += sign;
                rest = after;
                continue;
            }
            let end = rest.find('}').filter(|_| sign == "{");
            let Some(end) = end else {
                return Err(Problem::new(span, "a brace in a text stands twice: `{{` or `}}`"));
            };
            let (name, how) = rest[..end].split_once(':').unwrap_or((&rest[..end], ""));
            rest = &rest[end + 1..];
            let name = name.trim();
            let value = if name.is_empty() || name.parse::<usize>().is_ok() {
                let place = name.parse().unwrap_or_else(|_| {
                    next += 1;
                    next - 1
                });
                values.get(place).map(|(_, value)| value.clone())
            } else if let Some((_, value)) = values.iter().find(|(known, _)| known.as_deref() == Some(name)) {
                Some(value.clone())
            } else {
                let mut parts = name.split('.');
                let first = parts.next().unwrap_or_default();
                let mut value = self.name(first, scope);
                if value.is_none() {
                    return Err(Problem::new(span, format!("there is no `{first}` here")));
                }
                for part in parts {
                    value = Some(self.field(&value.expect("it was checked"), part, span)?);
                }
                value
            };
            let value = value.ok_or_else(|| Problem::new(span, "there is no value for this `{}`"))?;
            out += &shown(&value, how).ok_or_else(|| {
                let kind = value.kind();
                Problem::new(span, format!("`{{{name}}}` is {kind}, which a text cannot show"))
            })?;
        }
    }
}

/// A value as `{:how}` writes it.
fn shown(value: &Value, how: &str) -> Option<String> {
    let mut how = how;
    let is_debug = how.ends_with('?');
    how = how.strip_suffix('?').unwrap_or(how);
    let mut signs = how.chars();
    let (mut fill, mut align) = (' ', None);
    let (first, second) = (signs.next(), signs.next());
    let is_align = |sign: Option<char>| matches!(sign, Some('<' | '>' | '^'));
    if is_align(second) {
        (fill, align) = (first?, second);
        how = &how[first?.len_utf8() + 1..];
    } else if is_align(first) {
        align = first;
        how = &how[1..];
    }
    let has_plus = how.starts_with('+');
    how = how.strip_prefix('+').unwrap_or(how);
    let is_zero = how.starts_with('0') && how.len() > 1;
    let (width, digits) = how.split_once('.').unwrap_or((how, ""));
    let width: usize = if width.is_empty() { 0 } else { width.parse().ok()? };
    let digits: Option<usize> = if digits.is_empty() { None } else { Some(digits.parse().ok()?) };

    let is_number = matches!(value, Value::Int(_) | Value::Float(_));
    let mut text = match value {
        Value::Int(value) => value.to_string(),
        Value::Float(value) => match digits {
            Some(digits) => format!("{value:.digits$}"),
            None if is_debug => format!("{value:?}"),
            None => value.to_string(),
        },
        Value::Bool(value) => value.to_string(),
        Value::Text(text) if is_debug => format!("{text:?}"),
        Value::Text(text) => match digits {
            Some(digits) => text.chars().take(digits).collect(),
            None => text.to_string(),
        },
        Value::Char(letter) => letter.to_string(),
        Value::Name(name) if is_debug => name.rsplit("::").next().unwrap_or(name).to_string(),
        Value::Option(None) if is_debug => "None".into(),
        Value::Option(Some(value)) if is_debug => format!("Some({})", shown(value, "?")?),
        Value::List(list) if is_debug => {
            format!("[{}]", list.iter().map(|value| shown(value, "?")).collect::<Option<Vec<_>>>()?.join(", "))
        }
        _ => return None,
    };
    if has_plus && is_number && !text.starts_with('-') {
        text.insert(0, '+');
    }
    let missing = width.saturating_sub(text.chars().count());
    if is_zero && is_number && align.is_none() {
        let sign = usize::from(text.starts_with(['-', '+']));
        text.insert_str(sign, &"0".repeat(missing));
        return Some(text);
    }
    let fill = |count: usize| fill.to_string().repeat(count);
    Some(match align.unwrap_or(if is_number { '>' } else { '<' }) {
        '>' => fill(missing) + &text,
        '^' => fill(missing / 2) + &text + &fill(missing - missing / 2),
        _ => text + &fill(missing),
    })
}
