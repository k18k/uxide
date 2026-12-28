//! What a request is, and how it becomes one that can be sent.

use serde::{Deserialize, Serialize};
use uxide::prelude::*;

pub const METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

/// A name with a value: a parameter, a header or a variable.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Pair {
    pub name: String,
    pub value: String,
    /// Whether it is sent.
    pub on: bool,
}

impl Pair {
    pub fn new(name: &str, value: &str) -> Pair {
        Pair { name: name.into(), value: value.into(), on: true }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub enum BodyKind {
    #[default]
    None,
    Json,
    Form,
    Text,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub enum AuthKind {
    #[default]
    None,
    Bearer,
    Basic,
}

/// A request as the user writes it, with variables like `{{server}}` in it. What signs in is not
/// a part of it: that goes into the keyring of the computer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    pub id: u64,
    pub name: String,
    pub method: String,
    pub url: String,
    pub params: Vec<Pair>,
    pub headers: Vec<Pair>,
    pub auth: AuthKind,
    pub user: String,
    pub body_kind: BodyKind,
    pub body: String,
}

impl Draft {
    /// The name, or the part of the address that tells it from others.
    pub fn title(&self) -> String {
        if !self.name.trim().is_empty() {
            return self.name.clone();
        }
        let url = self.url.split_once("://").map_or(self.url.as_str(), |(_, rest)| rest);
        if url.is_empty() { "New request".to_string() } else { url.to_string() }
    }

    /// What is sent, or why it cannot be.
    pub fn request(&self, secret: &str, variables: &[Pair]) -> Result<Request, String> {
        let fill = |text: &str| fill(text, variables);
        let mut url = fill(self.url.trim())?;
        if url.is_empty() {
            return Err("There is no address yet.".to_string());
        }
        if !url.contains("://") {
            // As browsers do; a server on this computer rarely has a certificate.
            let host = url.split(['/', ':', '?']).next().unwrap_or_default();
            let scheme = if matches!(host, "localhost" | "127.0.0.1") { "http" } else { "https" };
            url = format!("{scheme}://{url}");
        }
        let (mut address, place) = match url.split_once('#') {
            Some((address, place)) => (address.to_string(), Some(place)),
            None => (url.clone(), None),
        };
        for pair in self.params.iter().filter(|pair| pair.on && !pair.name.is_empty()) {
            address.push(if address.contains('?') { '&' } else { '?' });
            address += &format!("{}={}", encode(&fill(&pair.name)?), encode(&fill(&pair.value)?));
        }
        if let Some(place) = place {
            address += &format!("#{place}");
        }

        let mut request = Request::new(&self.method, address);
        for pair in self.headers.iter().filter(|pair| pair.on && !pair.name.is_empty()) {
            request = request.header(fill(&pair.name)?.trim(), &fill(&pair.value)?);
        }
        match self.auth {
            AuthKind::None => {}
            AuthKind::Bearer => request = request.header("Authorization", &format!("Bearer {}", fill(secret)?)),
            AuthKind::Basic => {
                let both = format!("{}:{}", fill(&self.user)?, fill(secret)?);
                // `Bytes` are written as Base64.
                let coded = serde_json::to_value(Bytes(both.into_bytes())).unwrap_or_default();
                request = request.header("Authorization", &format!("Basic {}", coded.as_str().unwrap_or_default()));
            }
        }
        let kind = match self.body_kind {
            BodyKind::None => return Ok(request),
            BodyKind::Json => "application/json",
            BodyKind::Form => "application/x-www-form-urlencoded",
            BodyKind::Text => "text/plain; charset=utf-8",
        };
        let body = fill(&self.body)?;
        // The one that the user has written wins.
        if request.header_value("Content-Type").is_some() {
            request.body = Some(body.into_bytes());
            return Ok(request);
        }
        Ok(request.body(kind, body))
    }
}

/// Puts the values of variables in the place of their names: `{{server}}/users`.
pub fn fill(text: &str, variables: &[Pair]) -> Result<String, String> {
    let (mut filled, mut rest) = (String::new(), text);
    while let Some((before, after)) = rest.split_once("{{") {
        let Some((name, after)) = after.split_once("}}") else { break };
        // The braces of JSON can stand like this too.
        let is_name = |letter: char| letter.is_alphanumeric() || matches!(letter, '_' | '-' | '.');
        let name = name.trim();
        filled += before;
        if name.is_empty() || !name.chars().all(is_name) {
            filled += "{{";
            rest = &rest[before.len() + 2..];
            continue;
        }
        let known = variables.iter().find(|pair| pair.on && pair.name == name);
        filled += &known.ok_or_else(|| format!("There is no variable `{name}`."))?.value;
        rest = after;
    }
    Ok(filled + rest)
}

/// For a name or a value in the query of an address.
pub fn encode(text: &str) -> String {
    let mut coded = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            coded.push(byte.into());
        } else {
            coded += &format!("%{byte:02X}");
        }
    }
    coded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_and_parameters_become_an_address() {
        let draft = Draft {
            method: "GET".into(),
            url: "{{server}}/users#top".into(),
            params: vec![Pair::new("name", "Ada & Bob"), Pair { on: false, ..Pair::new("page", "2") }],
            headers: vec![Pair::new("X-Key", "{{ key }}")],
            ..Draft::default()
        };
        let variables = [Pair::new("server", "localhost:8080"), Pair::new("key", "7")];
        let request = draft.request("", &variables).unwrap();
        assert_eq!(request.url, "http://localhost:8080/users?name=Ada%20%26%20Bob#top");
        assert_eq!(request.header_value("X-Key"), Some("7"));
        assert_eq!(draft.request("", &[]).unwrap_err(), "There is no variable `server`.");
    }

    #[test]
    fn the_braces_of_json_are_not_variables() {
        assert_eq!(fill(r#"{"a":{"b":{{n}}}}"#, &[Pair::new("n", "1")]).unwrap(), r#"{"a":{"b":1}}"#);
        assert_eq!(fill(r#"{{"a": 1}}"#, &[]).unwrap(), r#"{{"a": 1}}"#);
        assert_eq!(fill("{{open", &[]).unwrap(), "{{open");
    }

    #[test]
    fn a_name_and_a_password_are_sent_as_base64() {
        let draft = Draft { url: "a.b".into(), auth: AuthKind::Basic, user: "Ada".into(), ..Draft::default() };
        let request = draft.request("pass", &[]).unwrap();
        assert_eq!(request.url, "https://a.b");
        assert_eq!(request.header_value("Authorization"), Some("Basic QWRhOnBhc3M="));
    }
}
