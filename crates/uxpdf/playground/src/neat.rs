//! Straightens the lines of code: how far each is moved in, and what is empty.
//!
//! It changes spaces at the beginning and the end of lines, and nothing else, so it
//! cannot break anything. rustfmt is too large for a page.

/// For each line how deep it is, or `None` inside of a text over several lines.
fn depths(code: &str) -> Vec<Option<usize>> {
    let bytes = code.as_bytes();
    let mut depths = Vec::new();
    let (mut depth, mut at, mut line_start, mut is_text) = (0_usize, 0, 0, false);
    let first_sign = |from: usize| code[from..].lines().next().unwrap_or_default().trim_start().chars().next();
    let own = |depth: usize, from: usize| {
        let closes = matches!(first_sign(from), Some('}' | ']' | ')'));
        depth.saturating_sub(usize::from(closes))
    };
    while at <= bytes.len() {
        if at == line_start {
            depths.push((!is_text).then(|| own(depth, at)));
        }
        let Some(byte) = bytes.get(at) else { break };
        match byte {
            b'\n' => line_start = at + 1,
            _ if is_text => match byte {
                // The sign after it, if it is not the end of the line.
                b'\\' if bytes.get(at + 1) != Some(&b'\n') => at += 1,
                b'"' => is_text = false,
                _ => {}
            },
            b'"' => is_text = true,
            b'/' if bytes.get(at + 1) == Some(&b'/') => {
                at += bytes[at..].iter().position(|byte| *byte == b'\n').unwrap_or(bytes.len() - at);
                continue;
            }
            // `'"'` and `'{'`, but not the `'a` of a lifetime.
            b'\'' if bytes.get(at + 2) == Some(&b'\'') => at += 2,
            b'\'' if bytes.get(at + 1) == Some(&b'\\') => at += 3,
            b'{' | b'(' | b'[' => depth += 1,
            b'}' | b')' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
        at += 1;
    }
    depths
}

pub fn neat(code: &str) -> String {
    let mut out = String::new();
    let mut empty = 0;
    for (line, depth) in code.split('\n').zip(depths(code)) {
        let Some(depth) = depth else {
            out += line;
            out.push('\n');
            continue;
        };
        let line = line.trim();
        if line.is_empty() {
            empty += 1;
            continue;
        }
        if empty > 0 && !out.is_empty() {
            out.push('\n');
        }
        empty = 0;
        out += &"    ".repeat(depth);
        out += line;
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_stand_under_what_they_belong_to() {
        let odd = "fn A() {\nuxpdf! {\n View {   \n\n\n  \"a {\"\n      // } a note\n'{'\n}\n  }\n}\n\n";
        let wanted = "fn A() {\n    uxpdf! {\n        View {\n\n            \"a {\"\n            // } a note\n            '{'\n        }\n    }\n}\n";
        assert_eq!(neat(odd), wanted);
        assert_eq!(neat(wanted), wanted);
    }

    #[test]
    fn a_text_over_several_lines_stays_as_it_is() {
        let code = "let a = \"one\n  two \\\" {\n   three\";\nlet b = 1;\n";
        assert_eq!(neat(code), code);
    }
}
