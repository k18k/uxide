//! JSON with a line for each value, and a color for each kind of it.

use uxide::prelude::*;

const KEY: Color = Color::Custom("key");
const TEXT: Color = Color::Custom("text");
const NUMBER: Color = Color::Custom("number");
const WORD: Color = Color::Custom("word");

/// The same JSON with spaces and lines. It keeps the order of the keys and every digit, which
/// reading it into a value would not. `None` if it is not JSON.
pub fn pretty(text: &str) -> Option<String> {
    serde_json::from_str::<serde::de::IgnoredAny>(text).ok()?;
    let mut pretty = String::with_capacity(text.len() * 2);
    let mut depth = 0;
    let line = |pretty: &mut String, depth: usize| {
        pretty.push('\n');
        pretty.extend(std::iter::repeat_n("  ", depth));
    };
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '"' => {
                pretty.push('"');
                let mut is_escaped = false;
                for letter in letters.by_ref() {
                    pretty.push(letter);
                    if letter == '"' && !is_escaped {
                        break;
                    }
                    is_escaped = letter == '\\' && !is_escaped;
                }
            }
            '{' | '[' => {
                pretty.push(letter);
                while letters.next_if(|next| next.is_whitespace()).is_some() {}
                // Nothing in it stays on one line.
                if let Some(end) = letters.next_if(|next| matches!(next, '}' | ']')) {
                    pretty.push(end);
                } else {
                    depth += 1;
                    line(&mut pretty, depth);
                }
            }
            '}' | ']' => {
                depth -= 1;
                line(&mut pretty, depth);
                pretty.push(letter);
            }
            ',' => {
                pretty.push(',');
                line(&mut pretty, depth);
            }
            ':' => pretty.push_str(": "),
            letter if letter.is_whitespace() => {}
            letter => pretty.push(letter),
        }
    }
    Some(pretty)
}

/// Parts with colors, for a text from [`pretty`] or a piece of it.
pub fn colored(text: &str) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let (length, color) = match first {
            '"' => {
                let mut is_escaped = false;
                let end = rest[1..].find(|letter| {
                    let is_end = letter == '"' && !is_escaped;
                    is_escaped = letter == '\\' && !is_escaped;
                    is_end
                });
                let length = end.map_or(rest.len(), |end| end + 2);
                (length, Some(if rest[length..].starts_with(':') { KEY } else { TEXT }))
            }
            '-' | '0'..='9' => {
                let is_number = |letter: char| letter.is_ascii_digit() || matches!(letter, '-' | '+' | '.' | 'e' | 'E');
                (rest.find(|letter| !is_number(letter)).unwrap_or(rest.len()), Some(NUMBER))
            }
            'a'..='z' => (rest.find(|letter: char| !letter.is_ascii_lowercase()).unwrap_or(rest.len()), Some(WORD)),
            _ => {
                let begins = |letter: char| matches!(letter, '"' | '-' | '0'..='9' | 'a'..='z');
                (rest.find(begins).unwrap_or(rest.len()), None)
            }
        };
        let (part, after) = rest.split_at(length);
        let span = Span::new(part);
        spans.push(match color {
            Some(color) => span.color(color),
            None => span,
        });
        rest = after;
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_gets_lines_and_loses_nothing() {
        let text = r#"{"b":[1,2.50,{}],"a":"x, \"y\": {","n":12345678901234567890,"e":[ ]}"#;
        let lines = "{\n  \"b\": [\n    1,\n    2.50,\n    {}\n  ],\n  \"a\": \"x, \\\"y\\\": {\",\n  \"n\": \
                     12345678901234567890,\n  \"e\": []\n}";
        assert_eq!(pretty(text).as_deref(), Some(lines));
        assert_eq!(pretty("<html>"), None);
    }

    #[test]
    fn each_kind_of_value_has_its_color() {
        let spans = colored("{\n  \"a\": \"b\",\n  \"c\": -1.5e3,\n  \"d\": null\n}");
        assert_eq!(spans.iter().map(|span| span.text.as_str()).collect::<String>().len(), 42);
        let colors: Vec<_> = spans.iter().filter_map(|span| Some((span.text.as_str(), span.color?))).collect();
        let expected =
            [("\"a\"", KEY), ("\"b\"", TEXT), ("\"c\"", KEY), ("-1.5e3", NUMBER), ("\"d\"", KEY), ("null", WORD)];
        assert_eq!(colors, expected);
    }
}
