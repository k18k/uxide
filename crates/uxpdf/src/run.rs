//! A command that makes documents.

use std::io::{IsTerminal, Read, Write};
use std::process::ExitCode;

use crate::{Error, Generator};

/// Runs these documents as a command, with the arguments it was started with.
/// `generators!` calls it.
pub fn run(generators: &[Generator]) -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let program = std::env::args().next().unwrap_or_default();
    let program = std::path::Path::new(&program).file_stem().map_or("report".into(), |name| name.to_string_lossy());
    match start(generators, &arguments, &program) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("error: {why}");
            ExitCode::FAILURE
        }
    }
}

fn help(generators: &[Generator], program: &str) -> String {
    let name = if generators.len() == 1 { "" } else { " <document>" };
    let mut help = format!(
        "Usage: {program}{name} [<file>] [--data <text>] [-o <file.pdf>]\n\n\
         The input comes from a file, from --data, or from another command:\n  \
         {program}{name} input.json\n  {program}{name} --data '{{\"month\": \"May\"}}'\n  \
         cat input.json | {program}{name}\n\n\
         The PDF goes into -o, or into a file with the name of the document. If the\n\
         output of the command goes into a file or to another command, so does the PDF;\n\
         `-o -` always does that.\n"
    );
    if generators.len() != 1 {
        help += "\nDocuments:\n";
        generators
            .iter()
            .for_each(|one| help += &format!("  {}{}\n", one.name, if one.takes_input { "" } else { "  (no input)" }));
    }
    help
}

fn start(generators: &[Generator], arguments: &[String], program: &str) -> Result<(), String> {
    let (mut free, mut data, mut out) = (Vec::new(), None, None);
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        let (name, value) =
            argument.split_once('=').map_or((argument.as_str(), None), |(name, value)| (name, Some(value)));
        let mut value = || value.map(str::to_string).or_else(|| arguments.next().cloned());
        match name {
            "-h" | "--help" => {
                print!("{}", help(generators, program));
                return Ok(());
            }
            "--data" => data = Some(value().ok_or("--data needs a text")?),
            "-o" | "--output" => out = Some(value().ok_or("-o needs a file")?),
            _ if name.starts_with('-') && name != "-" => return Err(format!("unknown option `{name}`, see --help")),
            _ => free.push(argument.as_str()),
        }
    }
    let mut free = free.into_iter();
    let generator = match generators {
        [only] => only,
        _ => {
            let names = generators.iter().map(|one| one.name).collect::<Vec<_>>().join(", ");
            let name = free.next().ok_or(format!("say which document: {names}"))?;
            generators
                .iter()
                .find(|one| one.name == name)
                .ok_or(format!("there is no document `{name}`, only: {names}"))?
        }
    };
    let file = free.next();
    if let Some(more) = free.next() {
        return Err(format!("`{more}` is too much: one input makes one document"));
    }
    let input = match (data, file) {
        (Some(_), Some(file)) => return Err(format!("take either --data or the file `{file}`")),
        _ if !generator.takes_input => Vec::new(),
        (Some(data), None) => data.into_bytes(),
        (None, Some("-")) => piped()?,
        // Raw data is easy to tell from a name: `report '{"month": "May"}'`.
        (None, Some(file)) if file.trim_start().starts_with(['{', '[', '"']) || file.contains('\n') => {
            file.as_bytes().to_vec()
        }
        (None, Some(file)) => std::fs::read(file)
            .map_err(|error| format!("could not read `{file}`: {error}. For data and not a file, write --data"))?,
        (None, None) if std::io::stdin().is_terminal() => return Err(format!("it needs data, see {program} --help")),
        (None, None) => piped()?,
    };

    let pdf = (generator.make)(input).map_err(|error| error.to_string())?;
    let rendered = pdf.render().map_err(|error| error.to_string())?;
    rendered.warnings().iter().for_each(|warning| eprintln!("warning: {warning}"));
    let mut screen = std::io::stdout();
    let path = match out {
        Some(path) if path == "-" => None,
        None if !screen.is_terminal() => None,
        None => Some(format!("{}.pdf", pdf.name())),
        Some(path) => Some(path),
    };
    let Some(path) = path else {
        return screen.write_all(rendered.bytes()).and_then(|()| screen.flush()).map_err(|error| error.to_string());
    };
    std::fs::write(&path, rendered.bytes())
        .map_err(|error| Error::File(error).to_string())
        .map_err(|error| format!("could not write `{path}`: {error}"))?;
    let pages = rendered.pages();
    eprintln!("{path}, {pages} {}", if pages == 1 { "page" } else { "pages" });
    Ok(())
}

fn piped() -> Result<Vec<u8>, String> {
    let mut input = Vec::new();
    std::io::stdin().read_to_end(&mut input).map_err(|error| format!("could not read the input: {error}"))?;
    Ok(input)
}
