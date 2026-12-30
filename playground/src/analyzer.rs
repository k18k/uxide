//! Suggestions, hints and mistakes for the editor, from rust-analyzer.
//!
//! One process serves all visitors: each question brings the whole code, and
//! rust-analyzer needs a few milliseconds for it. It never runs that code.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// What the page may ask for, as the protocol of rust-analyzer names it.
const QUESTIONS: &[&str] = &["completion", "hover", "signatureHelp", "diagnostic"];
/// After this it is started again: some code may have sent it into a loop.
const LONGEST_ANSWER: Duration = Duration::from_secs(5);
/// At the start it reads the standard library and compiles the macros.
const FIRST_ANSWER: Duration = Duration::from_secs(120);
const MOST_WAITING: usize = 20;

pub struct Analyzer {
    command: PathBuf,
    project: PathBuf,
    process: Mutex<Option<Process>>,
    waiting: AtomicUsize,
}

struct Process {
    child: Child,
    input: ChildStdin,
    answers: Receiver<(u64, String)>,
    last: u64,
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The command that `RUST_ANALYZER` names, the one of rustup, or the one that
/// comes with the extension of VS Code. None when `RUST_ANALYZER` is empty.
fn command() -> Option<PathBuf> {
    // An empty one is for a server that has no gigabyte for it.
    if let Some(command) = std::env::var_os("RUST_ANALYZER") {
        return Some(PathBuf::from(command)).filter(|command| !command.as_os_str().is_empty());
    }
    let rustup = Command::new("rustup").args(["which", "rust-analyzer"]).stderr(Stdio::null()).output();
    if let Some(found) = rustup.ok().filter(|answer| answer.status.success()) {
        return Some(String::from_utf8_lossy(&found.stdout).trim().into());
    }
    let extensions = PathBuf::from(std::env::var_os("HOME")?).join(".vscode/extensions");
    let mut found: Vec<_> = std::fs::read_dir(extensions)
        .ok()?
        .flatten()
        .filter(|folder| folder.file_name().to_string_lossy().starts_with("rust-lang.rust-analyzer-"))
        .map(|folder| folder.path().join("server/rust-analyzer"))
        .filter(|command| command.is_file())
        .collect();
    found.sort_by_key(|command| command.metadata().and_then(|data| data.modified()).ok());
    found.pop()
}

/// A text in JSON.
fn quoted(text: &str) -> String {
    let mut json = String::from('"');
    for letter in text.chars() {
        match letter {
            '"' | '\\' => json.extend(['\\', letter]),
            letter if letter < ' ' => json += &format!("\\{}{:04x}", 'u', letter as u32),
            letter => json.push(letter),
        }
    }
    json + "\""
}

/// The next message, or `None` at the end.
fn next_message(output: &mut impl BufRead) -> Option<String> {
    let mut length = 0;
    loop {
        let mut line = String::new();
        if output.read_line(&mut line).ok()? == 0 {
            return None;
        }
        match line.trim_end() {
            "" => break,
            line => length = line.strip_prefix("Content-Length: ").map_or(Some(length), |it| it.parse().ok())?,
        }
    }
    let mut message = vec![0; length];
    output.read_exact(&mut message).ok()?;
    String::from_utf8(message).ok()
}

/// The number of the question that this message answers.
fn answered(message: &str) -> Option<u64> {
    let (id, rest) = message.strip_prefix("{\"jsonrpc\":\"2.0\",\"id\":")?.split_once(',')?;
    if rest.starts_with("\"method\"") { None } else { id.parse().ok() }
}

impl Process {
    fn start(command: &Path, project: &Path) -> Option<Self> {
        let mut child = Command::new(command);
        child.current_dir(project).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        crate::build::few_variables(&mut child, false);
        let mut child = child.spawn().ok()?;
        let (input, output) = (child.stdin.take()?, child.stdout.take()?);
        let (sender, answers) = channel();
        std::thread::spawn(move || {
            let mut output = BufReader::new(output);
            while let Some(message) = next_message(&mut output) {
                // It has read everything: no answer, but `start` waits for it.
                let ready = message.contains("\"quiescent\":true").then_some(0);
                if let Some(id) = answered(&message).or(ready)
                    && sender.send((id, message)).is_err()
                {
                    break;
                }
            }
        });
        let mut process = Process { child, input, answers, last: 0 };
        let root = quoted(&format!("file://{}", project.display()));
        let capabilities = r#"{"experimental":{"serverStatusNotification":true},"textDocument":{"diagnostic":{},
            "hover":{"contentFormat":["markdown"]},
            "signatureHelp":{"signatureInformation":{"documentationFormat":["markdown"],"activeParameterSupport":true,
                "parameterInformation":{"labelOffsetSupport":true}}},
            "completion":{"contextSupport":true,"completionItem":{"snippetSupport":true,"labelDetailsSupport":true,
                "documentationFormat":["markdown"]}}}}"#;
        // The compiler itself runs when the page builds the app.
        let options = r#"{"checkOnSave":false,"cargo":{"target":"wasm32-unknown-unknown"},
            "hover":{"memoryLayout":{"enable":false}}}"#;
        let about = format!(
            r#"{{"processId":{},"rootUri":{root},"capabilities":{capabilities},"initializationOptions":{options}}}"#,
            std::process::id()
        );
        process.ask("initialize", &about, FIRST_ANSWER)?;
        process.tell("initialized", "{}")?;
        let file = file(project);
        let about = format!(r#"{{"textDocument":{{"uri":{file},"languageId":"rust","version":0,"text":""}}}}"#);
        process.tell("textDocument/didOpen", &about)?;
        process.wait_for(0, FIRST_ANSWER)?;
        Some(process)
    }

    fn send(&mut self, message: &str) -> Option<()> {
        write!(self.input, "Content-Length: {}\r\n\r\n{message}", message.len()).ok()?;
        self.input.flush().ok()
    }

    fn tell(&mut self, method: &str, about: &str) -> Option<()> {
        self.send(&format!(r#"{{"jsonrpc":"2.0","method":"{method}","params":{about}}}"#))
    }

    fn ask(&mut self, method: &str, about: &str, longest: Duration) -> Option<String> {
        self.last += 1;
        let id = self.last;
        self.send(&format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":{about}}}"#))?;
        self.wait_for(id, longest)
    }

    fn wait_for(&self, id: u64, longest: Duration) -> Option<String> {
        let started = Instant::now();
        loop {
            let (of, message) = self.answers.recv_timeout(longest.checked_sub(started.elapsed())?).ok()?;
            if of == id {
                return Some(message);
            }
        }
    }
}

/// The address of the only file, in JSON.
fn file(project: &Path) -> String {
    quoted(&format!("file://{}/src/lib.rs", project.display()))
}

impl Analyzer {
    /// Starts it in this project, without waiting until it is ready.
    pub fn new(project: PathBuf) -> Result<Arc<Self>, String> {
        let command = command().ok_or("add it with: rustup component add rust-analyzer rust-src")?;
        let (process, waiting) = (Mutex::new(None), AtomicUsize::new(0));
        let analyzer = Arc::new(Analyzer { command, project, process, waiting });
        let starting = analyzer.clone();
        std::thread::spawn(move || drop(starting.running()));
        Ok(analyzer)
    }

    fn running(&self) -> MutexGuard<'_, Option<Process>> {
        let mut process = self.process.lock().unwrap_or_else(|broken| broken.into_inner());
        if process.is_none() {
            *process = Process::start(&self.command, &self.project);
        }
        process
    }

    /// The answer as rust-analyzer writes it, in JSON. `path` is the question and
    /// the place in the code, such as `completion/10/4`, both counted from 0.
    pub fn answer(&self, path: &str, code: &str) -> Option<String> {
        let mut parts = path.split('/');
        let question = parts.next().filter(|question| QUESTIONS.contains(question))?;
        let mut number = || parts.next()?.parse::<u32>().ok();
        let (line, column) = (number()?, number()?);
        let before = self.waiting.fetch_add(1, Ordering::SeqCst);
        let running = (before < MOST_WAITING).then(|| self.running());
        self.waiting.fetch_sub(1, Ordering::SeqCst);
        let mut running = running?;
        let answer = running.as_mut().and_then(|process| {
            let (file, version, code) = (file(&self.project), process.last, quoted(code));
            let about = format!(
                r#"{{"textDocument":{{"uri":{file},"version":{version}}},"contentChanges":[{{"text":{code}}}]}}"#
            );
            process.tell("textDocument/didChange", &about)?;
            let about =
                format!(r#"{{"textDocument":{{"uri":{file}}},"position":{{"line":{line},"character":{column}}}}}"#);
            process.ask(&format!("textDocument/{question}"), &about, LONGEST_ANSWER)
        });
        if answer.is_none() {
            *running = None;
        }
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_arrives_as_it_was_written() {
        let line = format!("{}000a", "\\u");
        assert_eq!(quoted("a\"b\\c\nż"), format!(r#""a\"b\\c{line}ż""#));
    }

    #[test]
    fn answers_are_told_from_other_messages() {
        let two = "Content-Length: 38\r\n\r\n{\"jsonrpc\":\"2.0\",\"id\":7,\"result\":null}Content-Length: 2\r\n\r\n{}";
        let mut output = two.as_bytes();
        assert_eq!(next_message(&mut output).as_deref().and_then(answered), Some(7));
        assert_eq!(next_message(&mut output).as_deref(), Some("{}"));
        assert_eq!(next_message(&mut output), None);
        assert_eq!(answered(r#"{"jsonrpc":"2.0","id":7,"method":"a","params":{}}"#), None);
        assert_eq!(answered(r#"{"jsonrpc":"2.0","method":"a"}"#), None);
    }
}
