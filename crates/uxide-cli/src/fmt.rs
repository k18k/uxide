//! `uxide fmt`: rustfmt, and the inside of `ux!`, which rustfmt leaves alone.
//!
//! Elements, texts and conditions are laid out here. The Rust between them, such
//! as the value of a property, goes through rustfmt at the place and the width it
//! has, so both follow the same rules and the same `rustfmt.toml`.

use std::io::{Read, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::util::output;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Name,
    Text,
    /// Numbers, letters in quotes and lifetimes.
    Other,
    Sign(u8),
    Comment,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub kind: Kind,
    pub at: Range<usize>,
    /// How many lines end before it, after the token before.
    lines: usize,
}

/// Splits Rust into tokens. A text or a comment that does not end takes the rest.
pub fn tokens(source: &str) -> Vec<Token> {
    let bytes = source.as_bytes();
    let at = |index: usize| bytes.get(index).copied().unwrap_or(0);
    let is_name = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80;
    let find = |from: usize, text: &str| source.get(from..).and_then(|rest| rest.find(text)).map(|found| from + found);
    let mut tokens = Vec::new();
    let (mut index, mut lines) = (0, 0);
    while index < bytes.len() {
        let start = index;
        let byte = bytes[index];
        if byte.is_ascii_whitespace() {
            lines += usize::from(byte == b'\n');
            index += 1;
            continue;
        }
        // `r"…"`, `br#"…"#`, `b"…"`, `c"…"`
        let prefix = bytes[index..].iter().take_while(|byte| matches!(byte, b'r' | b'b' | b'c')).count();
        let hashes = bytes[index + prefix..].iter().take_while(|byte| **byte == b'#').count();
        let is_raw = prefix > 0 && bytes[index..index + prefix].contains(&b'r') && at(index + prefix + hashes) == b'"';
        let kind = if byte == b'/' && at(index + 1) == b'/' {
            index = find(index, "\n").unwrap_or(bytes.len());
            Kind::Comment
        } else if byte == b'/' && at(index + 1) == b'*' {
            let mut depth = 0;
            loop {
                match (at(index), at(index + 1)) {
                    (b'/', b'*') => (depth, index) = (depth + 1, index + 2),
                    (b'*', b'/') => (depth, index) = (depth - 1, index + 2),
                    _ => index += 1,
                }
                if depth == 0 || index >= bytes.len() {
                    break;
                }
            }
            Kind::Comment
        } else if is_raw {
            let end = format!("\"{}", "#".repeat(hashes));
            index = find(index + prefix + hashes + 1, &end).map_or(bytes.len(), |found| found + end.len());
            Kind::Text
        } else if byte == b'"' || prefix == 1 && at(index + 1) == b'"' {
            index += if byte == b'"' { 1 } else { 2 };
            while index < bytes.len() && bytes[index] != b'"' {
                index += if bytes[index] == b'\\' { 2 } else { 1 };
            }
            index += 1;
            Kind::Text
        } else if byte == b'\'' {
            // A letter in quotes ends with one; a lifetime does not.
            let letter = source[index + 1..].chars().next().map_or(1, char::len_utf8);
            if at(index + 1) == b'\\' {
                index = find(index + 3, "'").map_or(bytes.len(), |found| found + 1);
            } else if at(index + 1 + letter) == b'\'' {
                index += letter + 2;
            } else {
                index += 1;
                while is_name(at(index)) {
                    index += 1;
                }
            }
            Kind::Other
        } else if is_name(byte) {
            while is_name(at(index)) {
                index += 1;
            }
            if byte.is_ascii_digit() { Kind::Other } else { Kind::Name }
        } else {
            index += 1;
            Kind::Sign(byte)
        };
        index = index.min(bytes.len());
        tokens.push(Token { kind, at: start..index, lines });
        lines = 0;
    }
    tokens
}

/// Rust that rustfmt lays out: where it is in the source, what it needs around
/// it to be a statement, and how deep it stands.
struct Snippet {
    text: String,
    before: String,
    after: &'static str,
    depth: usize,
}

enum Item {
    /// A comment on its own line.
    Comment(String),
    Prop {
        name: String,
        value: usize,
    },
    /// A name that is its own value, a text, or a macro.
    Plain {
        text: String,
        is_prop: bool,
    },
    Element {
        name: String,
        body: Body,
        /// What stands behind `else`.
        otherwise: Option<Body>,
    },
    /// `{ expression }`
    Block(usize),
    /// `if …`, `else if …`, `else` and `for …`, each with its body.
    Branches(Vec<(Option<usize>, Body)>),
    Match {
        head: usize,
        arms: Vec<Arm>,
        comments: Vec<String>,
    },
}

struct Arm {
    comments: Vec<String>,
    is_apart: bool,
    head: usize,
    body: ArmBody,
    trailing: Option<String>,
}

enum ArmBody {
    Braces(Body),
    One(Box<Item>),
}

struct Entry {
    item: Item,
    /// An empty line stands before it.
    is_apart: bool,
    /// A comment behind it on the same line.
    trailing: Option<String>,
}

struct Body {
    entries: Vec<Entry>,
    /// The author began a new line after the `{`.
    is_tall: bool,
}

struct Parser<'a> {
    source: &'a str,
    tokens: &'a [Token],
    next: usize,
    snippets: Vec<Snippet>,
    /// The macros in the snippets. A name stands for each of them while rustfmt
    /// works, since it would lay out what is around them by their old shape.
    macros: Vec<String>,
}

/// What stands for a macro in a snippet.
fn stand_in(index: usize) -> String {
    format!("__{index}__")
}

/// The macro has something in it that this does not understand. It stays as it is.
struct Unknown;

impl Parser<'_> {
    fn kind(&self, ahead: usize) -> Option<Kind> {
        self.tokens.get(self.next + ahead).map(|token| token.kind)
    }

    fn text(&self, index: usize) -> &str {
        &self.source[self.tokens[index].at.clone()]
    }

    fn is(&self, ahead: usize, sign: u8) -> bool {
        self.kind(ahead) == Some(Kind::Sign(sign))
    }

    fn is_word(&self, word: &str) -> bool {
        self.kind(0) == Some(Kind::Name) && self.text(self.next) == word
    }

    /// Steps over one token, or over everything in a pair of brackets.
    fn skip(&mut self) -> Result<(), Unknown> {
        let mut depth = 0;
        loop {
            match self.kind(0).ok_or(Unknown)? {
                Kind::Sign(b'(' | b'[' | b'{') => depth += 1,
                Kind::Sign(b')' | b']' | b'}') => depth -= 1,
                _ => {}
            }
            self.next += 1;
            if depth <= 0 {
                return if depth == 0 { Ok(()) } else { Err(Unknown) };
            }
        }
    }

    fn snippet(
        &mut self,
        tokens: Range<usize>,
        before: String,
        after: &'static str,
        depth: usize,
    ) -> Result<usize, Unknown> {
        // A comment at the end would hide what comes after it.
        if tokens.is_empty() || self.tokens[tokens.end - 1].kind == Kind::Comment {
            return Err(Unknown);
        }
        let end = self.tokens[tokens.end - 1].at.end;
        let mut done = self.tokens[tokens.start].at.start;
        let mut text = String::new();
        for inside in macros(self.source, &self.tokens[tokens.clone()], 0) {
            // The tokens `ux`, `!` and `{` stand before the inside, and `}` after it.
            let (first, last) = (tokens.start + inside.start - 3, tokens.start + inside.end);
            let (from, to) = (self.tokens[first].at.start, self.tokens[last].at.end);
            text += &self.source[done..from];
            text += &stand_in(self.macros.len());
            let body = self.tokens[first + 2].at.start;
            self.macros.push(format!("ux! {}", &self.source[body..to]));
            done = to;
        }
        text += &self.source[done..end];
        self.snippets.push(Snippet { text, before, after, depth });
        Ok(self.snippets.len() - 1)
    }

    /// The value of a property, up to its comma.
    fn value(&mut self, name: &str, depth: usize) -> Result<usize, Unknown> {
        let start = self.next;
        while self.is_word("move") || self.is_word("async") {
            self.next += 1;
        }
        if self.is(0, b'|') {
            // The commas between the arguments of a closure.
            self.next += 1;
            while !self.is(0, b'|') {
                self.skip()?;
            }
            self.next += 1;
        }
        while self.next < self.tokens.len() && !self.is(0, b',') && !self.is(0, b'}') {
            if self.is(0, b':') && self.is(1, b':') && self.is(2, b'<') {
                self.next += 3;
                let mut open = 1;
                while open > 0 {
                    match self.kind(0).ok_or(Unknown)? {
                        Kind::Sign(b'<') => open += 1,
                        Kind::Sign(b'>') => open -= 1,
                        _ => {}
                    }
                    self.skip()?;
                }
            } else {
                self.skip()?;
            }
        }
        // As wide as `name: value,`, and a statement.
        let stand_in = "a".repeat(name.chars().count().saturating_sub(1).max(1));
        self.snippet(start..self.next, format!("{stand_in} = "), ";", depth)
    }

    /// What stands before the `{` of a condition.
    fn head(&mut self, depth: usize) -> Result<usize, Unknown> {
        let start = self.next;
        while !self.is(0, b'{') {
            self.skip()?;
        }
        self.snippet(start..self.next, String::new(), " {}", depth)
    }

    fn body(&mut self, depth: usize) -> Result<Body, Unknown> {
        if !self.is(0, b'{') {
            return Err(Unknown);
        }
        self.next += 1;
        let is_tall = self.tokens.get(self.next).is_some_and(|token| token.lines > 0);
        let entries = self.entries(depth)?;
        if !self.is(0, b'}') {
            return Err(Unknown);
        }
        self.next += 1;
        Ok(Body { entries, is_tall })
    }

    /// A comment on the line of what was read last.
    fn trailing(&mut self) -> Option<String> {
        let token = self.tokens.get(self.next).filter(|token| token.kind == Kind::Comment && token.lines == 0)?;
        let text = self.source[token.at.clone()].trim_end().to_string();
        // One in the middle of a line belongs to what follows.
        let ends = self.tokens.get(self.next + 1).is_none_or(|after| after.lines > 0);
        if !ends {
            return None;
        }
        self.next += 1;
        Some(text)
    }

    fn entries(&mut self, depth: usize) -> Result<Vec<Entry>, Unknown> {
        let mut entries: Vec<Entry> = Vec::new();
        while self.next < self.tokens.len() && !self.is(0, b'}') {
            let is_apart = self.tokens[self.next].lines > 1 && !entries.is_empty();
            let item = if self.kind(0) == Some(Kind::Comment) {
                self.next += 1;
                Item::Comment(self.text(self.next - 1).trim_end().to_string())
            } else {
                self.item(depth)?
            };
            let mut trailing = None;
            if !matches!(item, Item::Comment(_)) {
                if self.is(0, b',') {
                    self.next += 1;
                }
                trailing = self.trailing();
            }
            entries.push(Entry { item, is_apart, trailing });
        }
        Ok(entries)
    }

    fn item(&mut self, depth: usize) -> Result<Item, Unknown> {
        let start = self.next;
        match self.kind(0).ok_or(Unknown)? {
            Kind::Text => {
                self.next += 1;
                Ok(Item::Plain { text: self.text(start).to_string(), is_prop: false })
            }
            Kind::Sign(b'{') => {
                self.skip()?;
                Ok(Item::Block(self.snippet(start..self.next, String::new(), "", depth)?))
            }
            Kind::Name => {
                let word = self.text(start).to_string();
                match word.as_str() {
                    "if" | "for" => self.branches(depth),
                    "match" => self.arms(depth),
                    _ if self.is(1, b'{') => {
                        self.next += 1;
                        let body = self.body(depth + 1)?;
                        let mut otherwise = None;
                        if self.is_word("else") {
                            self.next += 1;
                            otherwise = Some(self.body(depth + 1)?);
                        }
                        Ok(Item::Element { name: word, body, otherwise })
                    }
                    _ if self.is(1, b':') && !self.is(2, b':') => {
                        self.next += 2;
                        let value = self.value(&word, depth)?;
                        Ok(Item::Prop { name: word, value })
                    }
                    _ if self.is(1, b'!') => {
                        self.next += 2;
                        self.skip()?;
                        let text =
                            self.source[self.tokens[start].at.start..self.tokens[self.next - 1].at.end].to_string();
                        Ok(Item::Plain { text, is_prop: false })
                    }
                    _ if self.next + 1 == self.tokens.len() || self.is(1, b',') || self.is(1, b'}') => {
                        self.next += 1;
                        Ok(Item::Plain { text: word, is_prop: true })
                    }
                    _ => Err(Unknown),
                }
            }
            _ => Err(Unknown),
        }
    }

    fn branches(&mut self, depth: usize) -> Result<Item, Unknown> {
        let mut branches = Vec::new();
        let head = self.head(depth)?;
        branches.push((Some(head), self.body(depth + 1)?));
        while self.is_word("else") {
            self.next += 1;
            // As wide as `} else if …`: the difference does not matter often.
            let head = if self.is_word("if") { Some(self.head(depth)?) } else { None };
            let is_last = head.is_none();
            branches.push((head, self.body(depth + 1)?));
            if is_last {
                break;
            }
        }
        Ok(Item::Branches(branches))
    }

    fn arms(&mut self, depth: usize) -> Result<Item, Unknown> {
        let head = self.head(depth)?;
        self.next += 1;
        let (mut arms, mut comments) = (Vec::new(), Vec::new());
        while !self.is(0, b'}') {
            let is_apart =
                self.tokens.get(self.next).ok_or(Unknown)?.lines > 1 && !arms.is_empty() && comments.is_empty();
            if self.kind(0) == Some(Kind::Comment) {
                comments.push(self.text(self.next).trim_end().to_string());
                self.next += 1;
                continue;
            }
            let start = self.next;
            while !(self.is(0, b'=') && self.is(1, b'>')) {
                self.skip()?;
            }
            let pattern = self.snippet(start..self.next, "match x { ".to_string(), " => {} }", depth)?;
            self.next += 2;
            let body = if self.is(0, b'{') {
                ArmBody::Braces(self.body(depth + 2)?)
            } else {
                ArmBody::One(Box::new(self.item(depth + 1)?))
            };
            if self.is(0, b',') {
                self.next += 1;
            }
            let trailing = self.trailing();
            arms.push(Arm { comments: std::mem::take(&mut comments), is_apart, head: pattern, body, trailing });
        }
        self.next += 1;
        Ok(Item::Match { head, arms, comments })
    }
}

struct Printer<'a> {
    /// The snippets after rustfmt, without what was put around them.
    rust: &'a [String],
    width: usize,
    tab: usize,
}

impl Printer<'_> {
    fn indent(&self, depth: usize) -> String {
        " ".repeat(depth * self.tab)
    }

    /// The whole item on one line, if it can be.
    fn flat(&self, item: &Item) -> Option<String> {
        let one_line = |text: &String| (!text.contains('\n')).then(|| text.clone());
        match item {
            Item::Comment(_) | Item::Match { .. } => None,
            Item::Plain { text, .. } => one_line(text),
            Item::Prop { name, value } => Some(format!("{name}: {}", one_line(&self.rust[*value])?)),
            Item::Block(code) => {
                let code = &self.rust[*code];
                if let Some(short) = one_line(code) {
                    return Some(short);
                }
                // rustfmt gives every block lines of its own.
                let mut lines = code.lines().map(str::trim);
                match (lines.next(), lines.next(), lines.next(), lines.next()) {
                    (Some("{"), Some(only), Some("}"), None) if !only.ends_with(';') => Some(format!("{{ {only} }}")),
                    _ => None,
                }
            }
            Item::Element { name, body, otherwise } => {
                let element = format!("{name} {}", self.flat_body(body)?);
                Some(match otherwise {
                    Some(otherwise) => format!("{element} else {}", self.flat_body(otherwise)?),
                    None => element,
                })
            }
            Item::Branches(branches) => {
                let mut text = String::new();
                for (index, (head, body)) in branches.iter().enumerate() {
                    text += if index > 0 { " else " } else { "" };
                    if let Some(head) = head {
                        text += &one_line(&self.rust[*head])?;
                        text.push(' ');
                    }
                    text += &self.flat_body(body)?;
                }
                Some(text)
            }
        }
    }

    fn flat_body(&self, body: &Body) -> Option<String> {
        if body.is_tall {
            return None;
        }
        if body.entries.is_empty() {
            return Some("{}".to_string());
        }
        let mut text = String::from("{ ");
        for (index, entry) in body.entries.iter().enumerate() {
            if entry.trailing.is_some() {
                return None;
            }
            text += &self.flat(&entry.item)?;
            let is_last = index + 1 == body.entries.len();
            let is_prop = matches!(entry.item, Item::Prop { .. } | Item::Plain { is_prop: true, .. });
            text += if is_prop && !is_last { ", " } else { " " };
        }
        text.push('}');
        Some(text)
    }

    /// Writes an item that starts at `depth`, after `used` letters on its line, with
    /// `after` letters to follow.
    fn item(&self, item: &Item, depth: usize, used: usize, after: usize) -> String {
        if let Some(flat) = self.flat(item)
            && used + flat.chars().count() + after <= self.width
        {
            return flat;
        }
        match item {
            Item::Comment(text) | Item::Plain { text, .. } => text.clone(),
            Item::Prop { name, value } => {
                let value = &self.rust[*value];
                let space = if value.starts_with('\n') { "" } else { " " };
                format!("{name}:{space}{value}")
            }
            Item::Block(code) => self.rust[*code].clone(),
            Item::Element { name, body, otherwise: None } => format!("{name} {}", self.tall_body(body, depth)),
            Item::Element { name, body, otherwise: Some(otherwise) } => {
                let body = if body.entries.is_empty() { "{}".to_string() } else { self.tall_body(body, depth) };
                format!("{name} {body} else {}", self.tall_body(otherwise, depth))
            }
            Item::Branches(branches) => {
                let mut text = String::new();
                for (index, (head, body)) in branches.iter().enumerate() {
                    text += if index > 0 { " else " } else { "" };
                    if let Some(head) = head {
                        text += &self.rust[*head];
                        text.push(' ');
                    }
                    text += &self.tall_body(body, depth);
                }
                text
            }
            Item::Match { head, arms, comments } => {
                let inside = self.indent(depth + 1);
                let mut text = format!("{} {{\n", self.rust[*head]);
                for arm in arms {
                    text += if arm.is_apart { "\n" } else { "" };
                    for comment in &arm.comments {
                        text += &format!("{inside}{comment}\n");
                    }
                    let pattern = format!("{inside}{} => ", self.rust[arm.head]);
                    let used = pattern.lines().last().unwrap_or_default().chars().count();
                    text += &pattern;
                    match &arm.body {
                        ArmBody::Braces(body) => match self.flat_body(body) {
                            Some(flat) if used + flat.chars().count() <= self.width => text += &flat,
                            _ => text += &self.tall_body(body, depth + 1),
                        },
                        ArmBody::One(item) => text += &(self.item(item, depth + 1, used, 1) + ","),
                    }
                    if let Some(comment) = &arm.trailing {
                        text += &format!(" {comment}");
                    }
                    text.push('\n');
                }
                for comment in comments {
                    text += &format!("{inside}{comment}\n");
                }
                text + &self.indent(depth) + "}"
            }
        }
    }

    fn tall_body(&self, body: &Body, depth: usize) -> String {
        if body.entries.is_empty() {
            return "{}".to_string();
        }
        format!("{{\n{}{}}}", self.lines(&body.entries, depth + 1), self.indent(depth))
    }

    fn lines(&self, entries: &[Entry], depth: usize) -> String {
        let indent = self.indent(depth);
        let mut text = String::new();
        for entry in entries {
            let is_prop = matches!(entry.item, Item::Prop { .. } | Item::Plain { is_prop: true, .. });
            text += if entry.is_apart { "\n" } else { "" };
            text += &indent;
            text += &self.item(&entry.item, depth, indent.len(), usize::from(is_prop));
            text += if is_prop { "," } else { "" };
            if let Some(comment) = &entry.trailing {
                text += &format!(" {comment}");
            }
            text.push('\n');
        }
        text
    }
}

/// The rules of the project, from its `rustfmt.toml`.
pub struct Rules {
    dir: PathBuf,
    edition: String,
    width: usize,
    tab: usize,
}

impl Rules {
    pub fn of(dir: &Path) -> Rules {
        let config = output(Command::new("rustfmt").current_dir(dir).args(["--print-config", "current", "."]));
        let config = config.unwrap_or_default();
        let number = |name: &str, usual: usize| {
            let line = config.lines().find_map(|line| line.strip_prefix(name)?.trim().strip_prefix('='));
            line.and_then(|value| value.trim().parse().ok()).unwrap_or(usual)
        };
        // The nearest Cargo.toml with an edition; a member can take that of its workspace.
        let edition = dir.ancestors().find_map(|dir| {
            let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).ok()?;
            let value =
                manifest.lines().find_map(|line| line.trim().strip_prefix("edition")?.trim().strip_prefix('='))?;
            Some(value.trim().trim_matches('"').to_string()).filter(|value| value.starts_with("20"))
        });
        Rules {
            dir: dir.to_path_buf(),
            edition: edition.unwrap_or_else(|| "2024".to_string()),
            width: number("max_width", 100),
            tab: number("tab_spaces", 4),
        }
    }

    fn rustfmt(&self, source: &str) -> Result<String, String> {
        let mut child = Command::new("rustfmt")
            .current_dir(&self.dir)
            .args(["--edition", &self.edition, "--emit", "stdout", "--quiet"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("could not start rustfmt: {error}. Add it with `rustup component add rustfmt`"))?;
        let mut input = child.stdin.take().ok_or("rustfmt takes no input")?;
        let source = source.to_string();
        // On a thread of its own: rustfmt may answer before it has read everything.
        let writer = std::thread::spawn(move || input.write_all(source.as_bytes()));
        let answer = child.wait_with_output().map_err(|error| error.to_string())?;
        let _ = writer.join();
        if !answer.status.success() {
            return Err(String::from_utf8_lossy(&answer.stderr).trim().to_string());
        }
        String::from_utf8(answer.stdout).map_err(|error| error.to_string())
    }

    /// Lays out all snippets at once, each at its depth.
    fn snippets(&self, snippets: &[Snippet]) -> Option<Vec<String>> {
        let mut file = String::new();
        for (index, Snippet { text, before, after, depth }) in snippets.iter().enumerate() {
            let depth = (*depth).saturating_sub(1);
            let (open, close) = ("{\n".repeat(depth), "}\n".repeat(depth));
            file += &format!("fn uxide_{index}() {{\n{open}__;\n{before}{text}{after}\n{close}}}\n");
        }
        let laid_out = self.rustfmt(&file).ok()?;
        let mut found = Vec::new();
        let mut rest = laid_out.as_str();
        for (index, Snippet { before, after, depth, .. }) in snippets.iter().enumerate() {
            let start = rest.find(&format!("fn uxide_{index}() {{\n"))?;
            let next =
                rest[start..].find(&format!("fn uxide_{}() {{", index + 1)).map_or(rest.len(), |next| start + next);
            let lines: Vec<&str> = rest[start..next].trim_end().lines().collect();
            let depth = (*depth).saturating_sub(1);
            let code = lines.get(depth + 2..lines.len().checked_sub(depth + 1)?)?;
            // Without the first statement, rustfmt would put a short block on one line.
            // Taken apart again as it was put together.
            let code = if before.starts_with("match") {
                let arm = code.get(1..code.len().checked_sub(1)?)?.join("\n");
                arm.trim_end().strip_suffix("=> {}")?.trim().to_string()
            } else {
                let code = code.join("\n");
                let code = code.trim_start().strip_prefix(before.trim_end())?;
                let code = code.trim_end().strip_suffix(after.trim())?;
                if code.starts_with('\n') { code.trim_end().to_string() } else { code.trim().to_string() }
            };
            found.push(code);
            rest = &rest[next..];
        }
        Some(found)
    }

    /// Lays out one file. `None` for a macro means that it stays as it is.
    pub fn format(&self, source: &str) -> Result<String, String> {
        let mut source = self.once(source)?;
        // rustfmt can choose another shape around a macro that is taller now.
        for _ in 0..3 {
            let next = self.once(&source)?;
            if next == source {
                break;
            }
            source = next;
        }
        Ok(source)
    }

    fn once(&self, source: &str) -> Result<String, String> {
        let mut source = self.rustfmt(source)?;
        // A `ux!` can stand in the value of another one: first the outer ones.
        for level in 0..12 {
            let tokens = tokens(&source);
            let macros = macros(&source, &tokens, level);
            if macros.is_empty() {
                break;
            }
            let mut result = String::new();
            let mut done = 0;
            for inside in macros {
                let Some(new) = self.inside(&source, &tokens[inside.clone()], &tokens[inside.start - 1]) else {
                    continue;
                };
                let (open, close) = (tokens[inside.start - 1].at.end, tokens[inside.end].at.start);
                result += &source[done..open];
                result += &new;
                done = close;
            }
            result += &source[done..];
            source = result;
        }
        Ok(source)
    }

    /// The new text between the braces of one `ux!`.
    fn inside(&self, source: &str, tokens: &[Token], open: &Token) -> Option<String> {
        let line = source[..open.at.start].rfind('\n').map_or(0, |end| end + 1);
        let before = &source[line..open.at.end];
        let depth = (before.len() - before.trim_start().len()) / self.tab;
        let mut parser = Parser { source, tokens, next: 0, snippets: Vec::new(), macros: Vec::new() };
        let is_tall = tokens.first()?.lines > 0;
        let entries = parser.entries(depth + 1).ok()?;
        if parser.next != tokens.len() {
            return None;
        }
        let rust = if parser.snippets.is_empty() { Vec::new() } else { self.snippets(&parser.snippets)? };
        let restore = |code: String| {
            parser.macros.iter().enumerate().fold(code, |code, (index, own)| code.replace(&stand_in(index), own))
        };
        let rust: Vec<String> = rust.into_iter().map(restore).collect();
        let printer = Printer { rust: &rust, width: self.width, tab: self.tab };
        let body = Body { entries, is_tall };
        if let Some(flat) = printer.flat_body(&body) {
            // Something can follow the macro, such as `}` or `;`.
            let end = tokens.last()?.at.end;
            let rest = source[end..].lines().next().unwrap_or_default().trim().chars().count();
            if before.chars().count() - 1 + flat.chars().count() + rest.saturating_sub(1) <= self.width {
                return Some(flat[1..flat.len() - 1].to_string());
            }
        }
        Some(format!("\n{}{}", printer.lines(&body.entries, depth + 1), " ".repeat(depth * self.tab)))
    }
}

/// The tokens inside every `ux! { … }` that stands in `level` others.
fn macros(source: &str, tokens: &[Token], level: usize) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut open: Vec<Option<usize>> = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        match token.kind {
            Kind::Sign(b'(' | b'[' | b'{') => {
                let is_ux = token.kind == Kind::Sign(b'{')
                    && index >= 2
                    && tokens[index - 1].kind == Kind::Sign(b'!')
                    && &source[tokens[index - 2].at.clone()] == "ux";
                open.push(is_ux.then_some(index));
            }
            Kind::Sign(b')' | b']' | b'}') => {
                if let Some(Some(start)) = open.pop()
                    && open.iter().flatten().count() == level
                    && start + 1 < index
                {
                    found.push(start + 1..index);
                }
            }
            _ => {}
        }
    }
    found
}

/// The Rust files of the crates in this folder's workspace.
pub fn files() -> Result<Vec<PathBuf>, String> {
    let metadata = output(Command::new("cargo").args(["metadata", "--no-deps", "--format-version", "1"]))?;
    let metadata: serde_json::Value = serde_json::from_str(&metadata).map_err(|error| error.to_string())?;
    let mut waiting: Vec<PathBuf> = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|package| package["targets"].as_array().into_iter().flatten())
        .filter_map(|target| Some(Path::new(target["src_path"].as_str()?).to_path_buf()))
        // `build.rs` stands beside everything else.
        .map(
            |path| if path.ends_with("build.rs") { path } else { path.parent().map(Path::to_path_buf).unwrap_or(path) },
        )
        .collect();
    let mut files = Vec::new();
    while let Some(path) = waiting.pop() {
        if path.is_dir() {
            let inside =
                std::fs::read_dir(&path).map_err(|error| format!("could not read {}: {error}", path.display()))?;
            waiting.extend(inside.flatten().map(|entry| entry.path()).filter(|path| !path.ends_with("target")));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    files.sort();
    files.dedup();
    Ok(files)
}

/// `uxide fmt`, `uxide fmt --check` and `uxide fmt src/lib.rs`.
pub fn run(paths: &[&str], check: bool) -> Result<(), String> {
    let files = if paths.is_empty() { files()? } else { paths.iter().map(PathBuf::from).collect() };
    let mut changed = Vec::new();
    let mut failed = Vec::new();
    let mut rules: Option<Rules> = None;
    for path in files {
        let source =
            std::fs::read_to_string(&path).map_err(|error| format!("could not read {}: {error}", path.display()))?;
        let dir = path.canonicalize().ok().and_then(|path| path.parent().map(Path::to_path_buf)).unwrap_or_default();
        if rules.as_ref().is_none_or(|rules| rules.dir != dir) {
            rules = Some(Rules::of(&dir));
        }
        let Some(rules) = &rules else { continue };
        match rules.format(&source) {
            Ok(new) if new == source => {}
            Ok(new) => {
                if !check {
                    std::fs::write(&path, new)
                        .map_err(|error| format!("could not write {}: {error}", path.display()))?;
                }
                changed.push(path);
            }
            Err(error) => failed.push(format!("{}: {error}", path.display())),
        }
    }
    let here = std::env::current_dir().and_then(|dir| dir.canonicalize()).unwrap_or_default();
    for path in &changed {
        let path = path.strip_prefix(&here).unwrap_or(path);
        println!("{} {}", if check { "Not formatted:" } else { "Formatted" }, path.display());
    }
    if !failed.is_empty() {
        return Err(failed.join("\n"));
    }
    if check && !changed.is_empty() {
        return Err("run `uxide fmt`".to_string());
    }
    Ok(())
}

/// `uxide fmt --stdin`, for editors: a file goes in and comes out.
pub fn stdin() -> Result<(), String> {
    let mut source = String::new();
    std::io::stdin().read_to_string(&mut source).map_err(|error| error.to_string())?;
    let dir = std::env::current_dir().map_err(|error| error.to_string())?;
    print!("{}", Rules::of(&dir).format(&source)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Rules;

    /// The body of a function with this `ux!`, laid out.
    fn laid_out(inside: &str) -> String {
        let rules = Rules { dir: std::env::temp_dir(), edition: "2024".into(), width: 100, tab: 4 };
        let new = rules.format(&format!("fn app() {{\n    ux! {{{inside}}}\n}}\n")).unwrap();
        assert_eq!(rules.format(&new).unwrap(), new, "a second time changes nothing");
        new.trim_start_matches("fn app() {\n").trim_end_matches("\n}\n").to_string()
    }

    #[test]
    fn elements_are_indented_and_values_go_through_rustfmt() {
        let new = laid_out(
            r#"
  View{padding:24,gap :  8,
      // The name.
      Text{bold:true,"Hello, {name}"}


      Button { on_click: move||count.update(|n|{*n+=1;log(*n)}), "Add" , }, // adds
      if count.get()>3{Text{"Many"}}else{ Spinner{} }
      { row(1,2) }
  }
"#,
        );
        let wanted = r#"    ux! {
        View {
            padding: 24,
            gap: 8,
            // The name.
            Text { bold: true, "Hello, {name}" }

            Button {
                on_click: move || {
                    count.update(|n| {
                        *n += 1;
                        log(*n)
                    })
                },
                "Add"
            } // adds
            if count.get() > 3 { Text { "Many" } } else { Spinner {} }
            { row(1, 2) }
        }
    }"#;
        assert_eq!(new, wanted);
    }

    #[test]
    fn cases_and_loops_keep_their_patterns() {
        let new = laid_out(
            r#" View { match posts.get() { Load::Loading=>Spinner{}, Load::Ready(posts) if !posts.is_empty()=>{ for post in posts{key:post.id, Row{post,"x"}} }
 // Nothing.
 _=>{} } }"#,
        );
        let wanted = r#"    ux! {
        View {
            match posts.get() {
                Load::Loading => Spinner {},
                Load::Ready(posts) if !posts.is_empty() => {
                    for post in posts { key: post.id, Row { post, "x" } }
                }
                // Nothing.
                _ => {}
            }
        }
    }"#;
        assert_eq!(new, wanted);
    }

    #[test]
    fn a_macro_inside_a_value_is_laid_out_too() {
        let new = laid_out(
            r#" List { count: 3, row: move |index: Signal<usize>| ux!{Text{text:move||format!("{}",index.get())}} } "#,
        );
        let wanted = r#"    ux! {
        List {
            count: 3,
            row: move |index: Signal<usize>| ux! {
                Text { text: move || format!("{}", index.get()) }
            },
        }
    }"#;
        assert_eq!(new, wanted);
    }

    #[test]
    fn what_it_does_not_understand_stays() {
        let odd = " View { padding  8  ,  < } ";
        assert_eq!(laid_out(odd), format!("    ux! {{{odd}}}"));
        assert_eq!(
            laid_out(r##" Text { r#"a "quoted" { text"#, '{' } "##),
            "    ux! { Text { r#\"a \"quoted\" { text\"#, '{' } }"
        );
    }
}
