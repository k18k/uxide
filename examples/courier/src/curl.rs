//! Commands for `curl`, which documentation is full of: read into a request, and written from one.

use uxide::prelude::*;

use crate::model::{AuthKind, BodyKind, Draft, Pair};

/// The words of a command, as a shell reads them.
fn words(command: &str) -> Vec<String> {
    let (mut words, mut word, mut is_word) = (Vec::new(), String::new(), false);
    let mut letters = command.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '\'' => {
                is_word = true;
                word.extend(letters.by_ref().take_while(|letter| *letter != '\''));
            }
            '"' => {
                is_word = true;
                while let Some(letter) = letters.next().filter(|letter| *letter != '"') {
                    match letter {
                        '\\' if letters.peek().is_some_and(|next| "\"\\$`".contains(*next)) => {
                            word.extend(letters.next())
                        }
                        letter => word.push(letter),
                    }
                }
            }
            // The end of a line that goes on in the next one.
            '\\' if letters.peek() == Some(&'\n') => drop(letters.next()),
            '\\' => {
                is_word = true;
                word.extend(letters.next());
            }
            letter if letter.is_whitespace() => {
                if std::mem::take(&mut is_word) {
                    words.push(std::mem::take(&mut word));
                }
            }
            letter => {
                is_word = true;
                word.push(letter);
            }
        }
    }
    if is_word {
        words.push(word);
    }
    words
}

/// Reads a command. The second value is the token or the password in it.
pub fn read(command: &str) -> Option<(Draft, String)> {
    let mut words = words(command).into_iter();
    if words.next()? != "curl" {
        return None;
    }
    let (mut draft, mut secret, mut body) = (Draft::default(), String::new(), Vec::new());
    while let Some(word) = words.next() {
        // `-XPOST` and `--request=POST` are the same as with a space.
        let (option, mut value) = match word.split_once('=') {
            Some((option, value)) if option.starts_with("--") => (option.to_string(), Some(value.to_string())),
            _ if word.starts_with('-') && !word.starts_with("--") && word.len() > 2 && word.is_char_boundary(2) => {
                let (option, value) = word.split_at(2);
                (option.to_string(), "XHdubAe".contains(&option[1..]).then(|| value.to_string()))
            }
            _ => (word.clone(), None),
        };
        let mut value = || value.take().or_else(|| words.next()).unwrap_or_default();
        match option.as_str() {
            "-X" | "--request" => draft.method = value().to_uppercase(),
            "-H" | "--header" => {
                let header = value();
                let (name, value) = header.split_once(':').unwrap_or((&header, ""));
                let (name, value) = (name.trim(), value.trim());
                match value.strip_prefix("Bearer ") {
                    Some(token) if name.eq_ignore_ascii_case("Authorization") => {
                        draft.auth = AuthKind::Bearer;
                        secret = token.to_string();
                    }
                    _ => draft.headers.push(Pair::new(name, value)),
                }
            }
            "-d" | "--data" | "--data-raw" | "--data-binary" | "--data-ascii" | "--data-urlencode" => {
                body.push(value())
            }
            "--json" => {
                draft.body_kind = BodyKind::Json;
                body.push(value());
            }
            "-u" | "--user" => {
                let both = value();
                let (user, password) = both.split_once(':').unwrap_or((&both, ""));
                draft.auth = AuthKind::Basic;
                (draft.user, secret) = (user.to_string(), password.to_string());
            }
            "-A" | "--user-agent" => draft.headers.push(Pair::new("User-Agent", &value())),
            "-e" | "--referer" => draft.headers.push(Pair::new("Referer", &value())),
            "-b" | "--cookie" => draft.headers.push(Pair::new("Cookie", &value())),
            "--url" => draft.url = value(),
            "-I" | "--head" => draft.method = "HEAD".to_string(),
            // These take a value that means nothing here.
            "-o" | "--output" | "-m" | "--max-time" | "--connect-timeout" | "--cacert" | "-x" | "--proxy" => {
                drop(value())
            }
            option if option.starts_with('-') => {}
            _ => draft.url = word,
        }
    }
    draft.body = body.join("&");
    let kind = draft.headers.iter().position(|pair| pair.name.eq_ignore_ascii_case("Content-Type"));
    if !draft.body.is_empty() && draft.body_kind == BodyKind::None {
        let mime = kind.map(|at| draft.headers[at].value.clone()).unwrap_or_default();
        let known = [("application/json", BodyKind::Json), ("application/x-www-form-urlencoded", BodyKind::Form)];
        draft.body_kind = match known.iter().find(|(name, _)| *name == mime) {
            Some((_, kind)) => *kind,
            None if mime.is_empty() => BodyKind::Form,
            None => BodyKind::Text,
        };
        // The kind says it already.
        if let Some(at) = kind.filter(|_| draft.body_kind != BodyKind::Text) {
            draft.headers.remove(at);
        }
    }
    if draft.method.is_empty() {
        draft.method = if draft.body.is_empty() { "GET" } else { "POST" }.to_string();
    }
    (!draft.url.is_empty()).then_some((draft, secret))
}

/// The command for a request that is ready to be sent.
pub fn write(request: &Request) -> String {
    let quoted = |text: &str| format!("'{}'", text.replace('\'', r"'\''"));
    let mut lines = vec![match request.method.as_str() {
        "GET" => format!("curl {}", quoted(&request.url)),
        // `-X HEAD` would wait for a body that does not come.
        "HEAD" => format!("curl --head {}", quoted(&request.url)),
        method => format!("curl -X {method} {}", quoted(&request.url)),
    }];
    lines.extend(request.headers.iter().map(|(name, value)| format!("-H {}", quoted(&format!("{name}: {value}")))));
    if let Some(body) = &request.body {
        lines.push(format!("--data-raw {}", quoted(&String::from_utf8_lossy(body))));
    }
    lines.join(" \\\n  ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_becomes_a_request() {
        let command = "curl -XPOST https://api.example.com/users \\\n -H 'Content-Type: application/json' \\\n \
                       -H \"X-Say: \\\"hi\\\"\" --data-raw '{\"name\": \"Ada\"}' -H 'Authorization: Bearer abc' -s --compressed";
        let (draft, token) = read(command).unwrap();
        assert_eq!((draft.method.as_str(), draft.url.as_str()), ("POST", "https://api.example.com/users"));
        assert_eq!(draft.headers, [Pair::new("X-Say", "\"hi\"")]);
        assert_eq!((draft.body_kind, draft.body.as_str()), (BodyKind::Json, "{\"name\": \"Ada\"}"));
        assert_eq!((draft.auth, token.as_str()), (AuthKind::Bearer, "abc"));
    }

    #[test]
    fn data_without_a_method_is_a_form_that_is_posted() {
        let (draft, password) = read("curl -u ada:pass:word example.com -d a=1 -d b=2").unwrap();
        assert_eq!((draft.method.as_str(), draft.body.as_str(), draft.body_kind), ("POST", "a=1&b=2", BodyKind::Form));
        assert_eq!((draft.user.as_str(), password.as_str()), ("ada", "pass:word"));
        assert_eq!(read("wget example.com"), None);
        assert_eq!(read("curl -s"), None);
    }

    #[test]
    fn what_was_written_can_be_read_again() {
        let request =
            Request::post("https://a.b/c?d=e f").header("X-A", "it's").body("application/json", "{\"a\":'b'}");
        let (draft, _) = read(&write(&request)).unwrap();
        assert_eq!((draft.method.as_str(), draft.url.as_str()), ("POST", "https://a.b/c?d=e f"));
        assert_eq!(draft.headers, [Pair::new("X-A", "it's")]);
        assert_eq!(draft.body, "{\"a\":'b'}");
    }
}
