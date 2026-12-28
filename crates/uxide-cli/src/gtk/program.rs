//! What a finished program needs of the system it runs on.

/// Its libraries, and the version of glibc.
#[derive(Debug, Default, PartialEq)]
pub struct Needs {
    /// Like `libgtk-4.so.1`.
    pub libraries: Vec<String>,
    /// Like `(2, 34)`.
    pub glibc: (u32, u32),
    /// Libraries that it looks for only when a module is used.
    pub later: Vec<&'static str>,
    pub is_64: bool,
}

/// What the modules open by their names.
const LATER: [&str; 3] = ["libgstreamer-1.0.so.0", "libzbar.so.0", "libwebkitgtk-6.0.so.4"];

fn contains(all: &[u8], part: &[u8]) -> bool {
    all.windows(part.len()).any(|window| window == part)
}

/// Reads a program in the format ELF, with the smaller end first as all these processors have it.
pub fn needs(program: &[u8]) -> Option<Needs> {
    if !program.starts_with(b"\x7fELF") || program.get(5) != Some(&1) {
        return None;
    }
    let is_64 = program.get(4) == Some(&2);
    let number = |at: usize, length: usize| {
        let bytes = program.get(at..at.checked_add(length)?)?;
        Some(bytes.iter().rev().fold(0_u64, |number, byte| number << 8 | u64::from(*byte)) as usize)
    };
    let word = if is_64 { 8 } else { 4 };
    let (table, size, count) = if is_64 {
        (number(32, 8)?, number(54, 2)?, number(56, 2)?)
    } else {
        (number(28, 4)?, number(42, 2)?, number(44, 2)?)
    };
    // Of each part: what it is, where it is in the file and in memory, and its size.
    let parts: Option<Vec<_>> = (0..count)
        .map(|index| {
            let at = table + index * size;
            let place = if is_64 { [at + 8, at + 16, at + 32] } else { [at + 4, at + 8, at + 16] };
            Some((number(at, 4)?, number(place[0], word)?, number(place[1], word)?, number(place[2], word)?))
        })
        .collect();
    let parts = parts?;
    const LOAD: usize = 1;
    const DYNAMIC: usize = 2;
    let (_, from, _, length) = *parts.iter().find(|part| part.0 == DYNAMIC)?;
    let entries: Vec<_> = (from..from + length)
        .step_by(word * 2)
        .map_while(|at| Some((number(at, word)?, number(at + word, word)?)))
        .take_while(|(kind, _)| *kind != 0)
        .collect();
    const NEEDED: usize = 1;
    const TEXTS: usize = 5;
    let texts = entries.iter().find(|(kind, _)| *kind == TEXTS)?.1;
    let loaded = |part: &&(usize, usize, usize, usize)| part.0 == LOAD && (part.2..part.2 + part.3).contains(&texts);
    let texts = parts.iter().find(loaded).map(|part| texts - part.2 + part.1)?;
    let text = |at: usize| {
        let rest = program.get(texts + at..)?;
        let end = rest.iter().position(|byte| *byte == 0)?;
        String::from_utf8(rest[..end].to_vec()).ok()
    };
    let libraries = entries.iter().filter(|(kind, _)| *kind == NEEDED).filter_map(|(_, at)| text(*at)).collect();
    let later = LATER.into_iter().filter(|name| contains(program, name.as_bytes())).collect();
    Some(Needs { libraries, glibc: glibc(program), later, is_64 })
}

/// The newest version that a function of glibc is wanted in.
fn glibc(program: &[u8]) -> (u32, u32) {
    const NAME: &[u8] = b"GLIBC_";
    let places = program.windows(NAME.len()).enumerate().filter(|(_, part)| *part == NAME);
    let version = |(at, _): (usize, &[u8])| {
        let rest = &program[at + NAME.len()..];
        let end = rest.iter().position(|byte| !byte.is_ascii_digit() && *byte != b'.')?;
        let (one, two) = std::str::from_utf8(&rest[..end]).ok()?.split_once('.')?;
        Some((one.parse().ok()?, two.split('.').next()?.parse().ok()?))
    };
    places.filter_map(version).max().unwrap_or_default()
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::needs;

    #[test]
    fn a_program_says_what_it_needs() {
        let own = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let needs = needs(&own).unwrap();
        assert!(needs.libraries.iter().any(|name| name == "libc.so.6"), "{needs:?}");
        assert!(needs.glibc >= (2, 17), "{needs:?}");
        assert!(super::needs(b"no program").is_none());
    }
}
