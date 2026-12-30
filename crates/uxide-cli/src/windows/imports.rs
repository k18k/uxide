//! The part of `dlltool` that Rust needs on Windows without Visual Studio: a library that says which
//! functions are in which file of the system. Rust asks for it with a list of names.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

/// Whether these are the arguments with which Rust calls a `dlltool`.
pub fn is_for_rust(arguments: &[OsString]) -> bool {
    let has = |flag: &str| arguments.iter().any(|argument| argument == flag);
    arguments.first().is_some_and(|first| first == "-d") && has("-D") && has("-l")
}

/// Does what the arguments of a `dlltool` ask for.
pub fn write(arguments: &[OsString]) -> Result<(), String> {
    let after = |flag: &str| {
        let place = arguments.iter().position(|argument| argument == flag);
        place.and_then(|place| arguments.get(place + 1)).ok_or_else(|| format!("`{flag}` is missing"))
    };
    let machine = after("-m")?;
    if machine != OsStr::new("i386:x86-64") {
        return Err(format!("there are no libraries for {}", machine.display()));
    }
    let (names, file) = (PathBuf::from(after("-d")?), after("-D")?.to_string_lossy());
    let names = std::fs::read_to_string(&names).map_err(|error| format!("{}: {error}", names.display()))?;
    let to = PathBuf::from(after("-l")?);
    std::fs::write(&to, library(&names, &file)?).map_err(|error| format!("{}: {error}", to.display()))
}

/// A function or a value in a file of the system.
struct Import<'a> {
    name: &'a str,
    /// Its number, if the file has no name for it.
    number: Option<u16>,
    is_data: bool,
}

/// Reads a line like `name`, `name @12 NONAME` or `name DATA`.
fn read(line: &str) -> Result<Option<Import<'_>>, String> {
    let mut words = line.split_whitespace();
    let Some(name) = words.next().filter(|word| *word != "EXPORTS" && !word.starts_with(';')) else { return Ok(None) };
    let mut import = Import { name, number: None, is_data: false };
    for word in words {
        match (word.strip_prefix('@').map(str::parse), word) {
            (Some(Ok(number)), _) => import.number = Some(number),
            (None, "DATA") => import.is_data = true,
            (None, "NONAME") => {}
            _ => return Err(format!("`{line}` is not understood")),
        }
    }
    Ok(Some(import))
}

/// The entry for one import, in the short form of
/// <https://learn.microsoft.com/windows/win32/debug/pe-format#import-library-format>.
fn entry(import: &Import, file: &str) -> Vec<u8> {
    const PROCESSOR: u16 = 0x8664;
    let names = format!("{}\0{file}\0", import.name);
    let by_name = u16::from(import.number.is_none());
    let mut entry = Vec::new();
    for half in [0, 0xffff, 0, PROCESSOR, 0, 0] {
        entry.extend(u16::to_le_bytes(half));
    }
    entry.extend((names.len() as u32).to_le_bytes());
    entry.extend(import.number.unwrap_or(0).to_le_bytes());
    entry.extend((u16::from(import.is_data) | by_name << 2).to_le_bytes());
    entry.extend(names.bytes());
    entry
}

fn member(archive: &mut Vec<u8>, name: &str, contents: &[u8]) {
    archive.extend(format!("{name:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n", 0, 0, 0, 644, contents.len()).bytes());
    archive.extend(contents);
    if contents.len() % 2 == 1 {
        archive.push(b'\n');
    }
}

/// An archive with an entry for each import, and at its beginning where each name is.
fn library(names: &str, file: &str) -> Result<Vec<u8>, String> {
    const START: &[u8] = b"!<arch>\n";
    const HEAD: usize = 60;
    let even = |size: usize| size + size % 2;
    let imports: Vec<_> = names.lines().filter_map(|line| read(line).transpose()).collect::<Result<_, _>>()?;
    let entries: Vec<_> = imports.iter().map(|import| entry(import, file)).collect();
    let symbols_of = |import: &Import| {
        let plain = (!import.is_data).then(|| import.name.to_string());
        [Some(format!("__imp_{}", import.name)), plain].into_iter().flatten().collect::<Vec<_>>()
    };
    let symbols: Vec<_> = imports.iter().map(symbols_of).collect();
    let count: usize = symbols.iter().map(Vec::len).sum();
    let letters: usize = symbols.iter().flatten().map(|name| name.len() + 1).sum();
    // The names of the entries stand in a place of their own, because they may be long.
    let long = format!("{file}/\n");
    let mut place = START.len() + HEAD + even(4 + 4 * count + letters) + HEAD + even(long.len());

    let mut index = (count as u32).to_be_bytes().to_vec();
    for (entry, symbols) in entries.iter().zip(&symbols) {
        symbols.iter().for_each(|_| index.extend((place as u32).to_be_bytes()));
        place += HEAD + even(entry.len());
    }
    symbols.iter().flatten().for_each(|name| index.extend(name.bytes().chain([0])));

    let mut archive = START.to_vec();
    member(&mut archive, "/", &index);
    member(&mut archive, "//", long.as_bytes());
    entries.iter().for_each(|entry| member(&mut archive, "/0", entry));
    Ok(archive)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_leads_from_each_name_to_its_entry() {
        let library = library("EXPORTS\nGetTickCount\nordinal @7 NONAME\n_environ DATA\n", "kernel32.dll").unwrap();
        let number = |at: usize| u32::from_be_bytes(library[at..at + 4].try_into().unwrap()) as usize;
        // Two names for a function, and one for a value.
        let count = number(68);
        assert_eq!(count, 5);
        let after = 72 + 4 * count;
        let names: Vec<_> = library[after..].split(|byte| *byte == 0).take(count).collect();
        let named = |place: usize| std::str::from_utf8(names[place]).unwrap().trim_start_matches("__imp_");
        for place in 0..count {
            let entry = &library[number(72 + 4 * place)..];
            assert_eq!(&entry[..3], b"/0 ");
            assert_eq!(&entry[62..64], [0xff, 0xff]);
            assert!(entry[80..].starts_with(format!("{}\0kernel32.dll\0", named(place)).as_bytes()));
        }
        let kinds: Vec<_> = [0, 2, 4].map(|place| library[number(72 + 4 * place) + 78]).to_vec();
        assert_eq!(kinds, [4, 0, 5]);
    }

    #[test]
    fn only_a_call_of_rust_is_taken_for_one() {
        let words = |text: &str| text.split(' ').map(OsString::from).collect::<Vec<_>>();
        assert!(is_for_rust(&words("-d a.def -D a.dll -l a.lib -m i386:x86-64 -f --64")));
        assert!(!is_for_rust(&words("run windows")));
    }
}
