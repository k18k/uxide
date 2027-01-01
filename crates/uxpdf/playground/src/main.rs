//! Makes the documentation of uxpdf: `book` puts a picture after each piece of code in
//! its pages, and `page` writes the playground. As a WebAssembly module, it is the
//! playground.

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod module {
    use std::cell::RefCell;

    use uxpdf::wasm;
    use uxv::Json;

    thread_local! {
        static FILE: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    }

    fn done(input: &[u8]) -> Vec<u8> {
        let input = String::from_utf8_lossy(input);
        let read = Json::parse(&input).unwrap_or_default();
        let text = |name: &str| read.get(name).and_then(Json::as_text).unwrap_or_default();
        match text("task") {
            "neat" => {
                let code = uxpdf_playground::neat::neat(text("code"));
                return Json::object().with("code", code).to_string().into_bytes();
            }
            "file" => return FILE.take(),
            _ => {}
        }
        let answer = match uxpdf_playground::make(text("code"), text("data")) {
            Ok(made) => {
                let size = made.bytes.len();
                FILE.set(made.bytes);
                let about = Json::object().with("name", made.name).with("pages", made.pages);
                about.with("warnings", made.warnings).with("size", size)
            }
            Err(problem) => {
                let about = Json::object().with("message", problem.message).with("line", problem.line);
                let about = about.with("column", problem.column).with("endLine", problem.end_line);
                Json::object().with("problem", about.with("endColumn", problem.end_column))
            }
        };
        answer.to_string().into_bytes()
    }

    #[unsafe(no_mangle)]
    extern "C" fn uxpdf_room(length: usize) -> *mut u8 {
        wasm::room(length)
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn uxpdf_seed(bytes: *mut u8, length: usize) {
        // SAFETY: the page passes what `uxpdf_room` gave, once.
        unsafe { wasm::seed(bytes, length) }
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn uxpdf_run(input: *mut u8, length: usize) {
        std::panic::set_hook(Box::new(|panic| {
            wasm::say(Json::object().with("panic", panic.to_string()).to_string().into_bytes())
        }));
        // SAFETY: the page passes what `uxpdf_room` gave, once.
        let input = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(input, length)) };
        wasm::say(done(&input));
    }

    #[unsafe(no_mangle)]
    extern "C" fn uxpdf_answer() -> *const u8 {
        wasm::answer()
    }

    #[unsafe(no_mangle)]
    extern "C" fn uxpdf_length() -> usize {
        wasm::length()
    }
}

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
fn main() {}

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
fn main() -> std::process::ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let done = match words[..] {
        ["book", from, to] => tasks::book(from.as_ref(), to.as_ref()),
        ["page", to] => tasks::page(to.as_ref()),
        _ => Err("uxpdf-playground book <from> <to> | page <file>".into()),
    };
    match done {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
mod tasks {
    use std::fmt::Write;
    use std::path::Path;

    macro_rules! templates {
        ($($name:literal: $title:literal,)*) => {
            [$(($name, $title, include_str!(concat!("../../templates/", $name, ".rs")), include_str!(concat!("../../templates/", $name, ".json")))),*]
        };
    }

    const TEMPLATES: [(&str, &str, &str, &str); 6] = templates! {
        "invoice": "Invoice",
        "monthly_report": "Monthly report",
        "letter": "Letter",
        "ticket": "Tickets with QR codes",
        "certificate": "Certificates",
        "resume": "Résumé",
    };

    /// Copies the pages of the book. A block that begins with three backquotes and
    /// `rust,picture` gets a picture of what it makes, and `{{template name}}` becomes that
    /// of a template.
    pub fn book(from: &Path, to: &Path) -> Result<(), String> {
        let text = |error: std::io::Error| format!("{}: {error}", from.display());
        std::fs::create_dir_all(to.join("pictures")).map_err(text)?;
        let mut files: Vec<_> =
            std::fs::read_dir(from).map_err(text)?.filter_map(|entry| Some(entry.ok()?.path())).collect();
        files.sort();
        let save =
            |name: &str, pages: &[String]| std::fs::write(to.join("pictures").join(name), &pages[0]).map_err(text);
        for file in files {
            let name = file.file_stem().and_then(|name| name.to_str()).unwrap_or_default().to_string();
            if file.extension().is_none_or(|end| end != "md") {
                continue;
            }
            let source = std::fs::read_to_string(&file).map_err(text)?;
            let (mut out, mut block, mut number) = (String::new(), None::<(String, String, String)>, 0);
            for (index, line) in source.lines().enumerate() {
                if let Some(template) = line.strip_prefix("{{template ").and_then(|rest| rest.strip_suffix("}}")) {
                    let found = TEMPLATES.iter().find(|(known, ..)| *known == template);
                    let (_, title, code, data) = found.ok_or(format!("{name}: there is no template {template}"))?;
                    let made =
                        uxpdf_playground::make(code, data).map_err(|problem| format!("{template}: {problem:?}"))?;
                    save(&format!("{template}.svg"), &made.pages)?;
                    let _ = writeln!(
                        out,
                        "<a href=\"playground/#{template}\"><img class=\"sheet\" src=\"pictures/{template}.svg\" alt=\"{title}\"></a>"
                    );
                    continue;
                }
                out += line;
                out.push('\n');
                if let Some(kind) = line.strip_prefix("```rust,picture") {
                    block = Some((kind.trim_start_matches(',').into(), String::new(), String::new()));
                } else if line == "```"
                    && let Some((kind, code, whole)) = block.take()
                {
                    // Small pages, as wide as the text of the book needs.
                    let make = |height: f64, end: &str| {
                        let page = format!("size = PageSize::points(440.0, {height:.1}), margin = 14");
                        let code: String = if code.contains("#[pdf") {
                            whole.replacen("#[pdf(", &format!("#[pdf({page}, "), 1)
                        } else {
                            let code = match code.trim_end().strip_suffix('}') {
                                Some(inside) => format!("{inside} {end} }}"),
                                None => code.clone(),
                            };
                            format!("#[pdf({page})] fn Piece() {{\n{code}\n}}")
                        };
                        uxpdf_playground::make(&code, "").map_err(|problem| {
                            format!(
                                "{name}.md, the block that ends in line {}: {} (its line {})",
                                index + 1,
                                problem.message,
                                problem.line
                            )
                        })
                    };
                    let given = kind.split(',').find_map(|part| part.strip_prefix("h")?.parse().ok());
                    let height = match given {
                        Some(height) => height,
                        // A text after everything says where that ends.
                        None => {
                            let made = make(800.0, "Text { font_size: 1, \"the end\" }")?;
                            let after = made.pages[0].rsplit("aria-label=\"the end\"").next().unwrap_or_default();
                            let place = after
                                .split("translate(")
                                .nth(1)
                                .and_then(|place| place.split([' ', ')']).nth(1)?.parse::<f64>().ok());
                            place.ok_or(format!("{name}.md, line {}: where does it end?", index + 1))? + 13.0
                        }
                    };
                    let made = make(height, "")?;
                    if !made.warnings.is_empty() {
                        return Err(format!("{name}.md, line {}: {:?}", index + 1, made.warnings));
                    }
                    number += 1;
                    for (page, picture) in made.pages.iter().enumerate() {
                        let picture_name = format!("{name}-{number}-{}.svg", page + 1);
                        save(&picture_name, std::slice::from_ref(picture))?;
                        let _ = writeln!(
                            out,
                            "\n<img class=\"piece\" src=\"pictures/{picture_name}\" alt=\"What the code above makes\">"
                        );
                    }
                    out.push('\n');
                } else if let Some((_, code, whole)) = &mut block {
                    // Hidden lines are for the compiler, which checks the same code.
                    // A block with a document needs them too.
                    let hidden = line.strip_prefix("# ");
                    *whole += hidden.unwrap_or(line);
                    whole.push('\n');
                    if hidden.is_none() {
                        *code += line;
                        code.push('\n');
                    }
                }
            }
            std::fs::write(to.join(format!("{name}.md")), out).map_err(text)?;
        }
        Ok(())
    }

    pub fn page(to: &Path) -> Result<(), String> {
        let about = |(name, title, code, data): &(&'static str, &'static str, &'static str, &'static str)| {
            uxv::Json::object().with("name", *name).with("title", *title).with("code", *code).with("data", *data)
        };
        // Nothing in it may end the element it stands in.
        let templates = uxv::Json::List(TEMPLATES.iter().map(about).collect()).to_string().replace("</", "<\\/");
        let page = include_str!("page.html").replace("{{templates}}", &templates);
        std::fs::write(to, page).map_err(|error| format!("{}: {error}", to.display()))
    }
}
