//! The part of Markdown that notes use, read into blocks.

use uxide::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    /// From 1 to 6, the largest first.
    Heading(u8, Vec<Span>),
    Paragraph(Vec<Span>),
    /// How deep it is, what stands before it, and the text.
    Item(usize, Marker, Vec<Span>),
    Quote(Vec<Span>),
    Code(String),
    Line,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Marker {
    Dot,
    Number(String),
    /// A task, and whether it is done.
    Task(bool),
}

pub fn blocks(text: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut paragraph: Vec<&str> = Vec::new();
    let mut lines = text.lines();
    let end = |paragraph: &mut Vec<&str>, blocks: &mut Vec<Block>| {
        if !paragraph.is_empty() {
            blocks.push(Block::Paragraph(inline(&std::mem::take(paragraph).join(" "))));
        }
    };
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if let Some(fence) = ["```", "~~~"].into_iter().find(|fence| trimmed.starts_with(fence)) {
            end(&mut paragraph, &mut blocks);
            let code: Vec<_> = lines.by_ref().take_while(|line| !line.trim().starts_with(fence)).collect();
            blocks.push(Block::Code(code.join("\n")));
            continue;
        }
        let single = single(line, trimmed);
        if single.is_some() || trimmed.is_empty() {
            end(&mut paragraph, &mut blocks);
        } else {
            paragraph.push(trimmed);
        }
        blocks.extend(single);
    }
    end(&mut paragraph, &mut blocks);
    blocks
}

/// A block that is one line.
fn single(line: &str, trimmed: &str) -> Option<Block> {
    let level = trimmed.bytes().take_while(|byte| *byte == b'#').count();
    if (1..=6).contains(&level)
        && let Some(title) = trimmed[level..].strip_prefix(' ')
    {
        return Some(Block::Heading(level as u8, inline(title.trim())));
    }
    let bare: String = trimmed.chars().filter(|letter| *letter != ' ').collect();
    if bare.len() >= 3 && ["-", "*", "_"].iter().any(|mark| bare.replace(mark, "").is_empty()) {
        return Some(Block::Line);
    }
    if let Some(quote) = trimmed.strip_prefix('>') {
        return Some(Block::Quote(inline(quote.trim())));
    }
    let depth =
        line.chars().take_while(|letter| letter.is_whitespace()).map(|letter| if letter == '\t' { 4 } else { 1 });
    let depth = depth.sum::<usize>() / 2;
    let item = |marker, text: &str| Some(Block::Item(depth, marker, inline(text.trim())));
    if let Some(text) = ["- ", "* ", "+ "].iter().find_map(|mark| trimmed.strip_prefix(mark)) {
        return match text.split_at_checked(4) {
            Some(("[ ] ", task)) => item(Marker::Task(false), task),
            Some(("[x] " | "[X] ", task)) => item(Marker::Task(true), task),
            _ => item(Marker::Dot, text),
        };
    }
    let (number, text) = trimmed.split_once(". ")?;
    let is_number = !number.is_empty() && number.len() < 10 && number.bytes().all(|byte| byte.is_ascii_digit());
    if is_number { item(Marker::Number(format!("{number}.")), text) } else { None }
}

/// Reads what is bold, slanted, code or a link inside of a line.
pub fn inline(text: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    read(text, &Span::default(), &mut spans);
    spans
}

fn read(text: &str, look: &Span, spans: &mut Vec<Span>) {
    let mut plain = String::new();
    let mut rest = text;
    let mut before = ' ';
    while let Some(letter) = rest.chars().next() {
        // An underscore inside of a word is a part of it.
        let begins_word = !before.is_alphanumeric();
        let found = match letter {
            '\\' => {
                let next = rest[1..].chars().next().filter(char::is_ascii_punctuation);
                plain.push(next.unwrap_or('\\'));
                rest = &rest[1 + next.map_or(0, char::len_utf8)..];
                before = ' ';
                continue;
            }
            '`' => between(rest, "`").map(|(inside, after)| {
                let code = Span { text: inside.into(), font: Some("monospace".into()), ..look.clone() };
                (vec![code.background(Color::Text.alpha(0.08))], after)
            }),
            '*' | '_' if letter == '*' || begins_word => {
                let double = if letter == '*' { "**" } else { "__" };
                let marks = [(double, look.clone().bold()), (&double[..1], look.clone().italic())];
                marks.into_iter().find_map(|(mark, look)| nested(rest, mark, &look))
            }
            '~' => nested(rest, "~~", &look.clone().strike()),
            '[' => link(rest).map(|(label, _, after)| {
                let mut inside = Vec::new();
                read(label, &look.clone().color(Color::Accent).underline(), &mut inside);
                (inside, after)
            }),
            _ => None,
        };
        match found {
            Some((inside, after)) => {
                flush(&mut plain, look, spans);
                spans.extend(inside);
                rest = after;
                before = ' ';
            }
            None => {
                plain.push(letter);
                before = letter;
                rest = &rest[letter.len_utf8()..];
            }
        }
    }
    flush(&mut plain, look, spans);
}

fn flush(plain: &mut String, look: &Span, spans: &mut Vec<Span>) {
    if !plain.is_empty() {
        spans.push(Span { text: std::mem::take(plain), ..look.clone() });
    }
}

/// What stands between two marks, and what comes after them.
fn between<'a>(text: &'a str, mark: &str) -> Option<(&'a str, &'a str)> {
    let text = text.strip_prefix(mark)?;
    let mut end = text.find(mark)?;
    // Of `**a *b***` the last two belong to the first ones.
    while text[end + mark.len()..].starts_with(&mark[..1]) && mark != "`" {
        end += 1;
    }
    let (inside, after) = (&text[..end], &text[end + mark.len()..]);
    (!inside.is_empty() && !inside.starts_with(' ') && !inside.ends_with(' ')).then_some((inside, after))
}

fn nested<'a>(text: &'a str, mark: &str, look: &Span) -> Option<(Vec<Span>, &'a str)> {
    let (inside, after) = between(text, mark)?;
    let mut spans = Vec::new();
    read(inside, look, &mut spans);
    Some((spans, after))
}

/// `[label](address)`
fn link(text: &str) -> Option<(&str, &str, &str)> {
    let (label, rest) = text.strip_prefix('[')?.split_once("](")?;
    let (address, after) = rest.split_once(')')?;
    (!label.is_empty() && !label.contains('\n')).then_some((label, address, after))
}

pub fn words(text: &str) -> usize {
    text.split_whitespace().filter(|word| word.chars().any(char::is_alphanumeric)).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(spans: &[Span]) -> String {
        spans.iter().map(|span| span.text.as_str()).collect()
    }

    #[test]
    fn lines_become_blocks() {
        let found = blocks(
            "# Title\nOne\ntwo\n\n- [x] done\n  - below\n3. third\n> said\n---\n```rust\nlet a = 1;\n\n# no\n```\n#tag",
        );
        let expected = [
            Block::Heading(1, inline("Title")),
            Block::Paragraph(inline("One two")),
            Block::Item(0, Marker::Task(true), inline("done")),
            Block::Item(1, Marker::Dot, inline("below")),
            Block::Item(0, Marker::Number("3.".into()), inline("third")),
            Block::Quote(inline("said")),
            Block::Line,
            Block::Code("let a = 1;\n\n# no".into()),
            Block::Paragraph(inline("#tag")),
        ];
        assert_eq!(found, expected);
    }

    #[test]
    fn marks_give_a_part_of_a_line_its_look() {
        let spans = inline("a **b *c*** `d*` [e](http://f) snake_case_name 2 * 3 \\*g\\*");
        assert_eq!(text(&spans), "a b c d* e snake_case_name 2 * 3 *g*");
        let find = |text: &str| spans.iter().find(|span| span.text == text).unwrap_or_else(|| panic!("{spans:?}"));
        assert_eq!((find("b ").weight, find("b ").italic), (Some(Weight::Bold), false));
        assert_eq!(find("d*").font.as_deref(), Some("monospace"));
        assert!(find("e").underline);
    }

    #[test]
    fn unfinished_marks_are_text() {
        for unfinished in ["**", "a ** b", "`", "[a](b", "\\", "~~", "__init__x", "- ", "ż**ó"] {
            assert_eq!(text(&inline(unfinished)).is_empty(), false, "{unfinished}");
            blocks(unfinished);
        }
        assert_eq!(words("- [ ] Buy *milk* — now"), 3);
    }
}
