//! Whether an Android library can be loaded by a phone with memory pages of
//! 16 KB. Google Play refuses apps for Android 15 and later without it:
//! https://developer.android.com/guide/practices/page-sizes

const PAGE: u64 = 0x4000;
const LOAD: u32 = 1;
/// The part that becomes read-only once the library is loaded.
const RELRO: u32 = 0x6474_e552;

/// What makes the linker lay a library out for them. Newer NDKs do it by
/// themselves; version 27 and older ones want to be told.
pub const LINK_ARGS: [&str; 2] = ["-Wl,-z,max-page-size=16384", "-Wl,-z,common-page-size=16384"];

struct Part {
    kind: u32,
    start: u64,
    size: u64,
    align: u64,
}

impl Part {
    fn end(&self) -> u64 {
        self.start.saturating_add(self.size)
    }
}

/// The parts of a library for a processor with 64 bits, and nothing for others:
/// those have pages of 4 KB everywhere.
fn parts(library: &[u8]) -> Option<Vec<Part>> {
    if !library.starts_with(b"\x7fELF\x02\x01") {
        return None;
    }
    let number = |at: usize, length: usize| {
        let bytes = library.get(at..at.checked_add(length)?)?;
        Some(bytes.iter().rev().fold(0_u64, |number, byte| number << 8 | u64::from(*byte)))
    };
    let (table, size, count) = (number(32, 8)? as usize, number(54, 2)? as usize, number(56, 2)? as usize);
    (0..count)
        .map(|index| {
            let at = table.checked_add(index * size)?;
            Some(Part {
                kind: number(at, 4)? as u32,
                start: number(at + 16, 8)?,
                size: number(at + 40, 8)?,
                align: number(at + 48, 8)?,
            })
        })
        .collect()
}

/// Says what is wrong with a library, if something is.
pub fn problem(library: &[u8]) -> Option<&'static str> {
    let parts = parts(library)?;
    let loaded = parts.iter().filter(|part| part.kind == LOAD);
    if loaded.clone().any(|part| part.align < PAGE) {
        return Some("it is laid out for pages of 4 KB");
    }
    // What follows on the same page would become read-only too.
    let fits = |relro: &Part| {
        relro.end().is_multiple_of(PAGE)
            || loaded.clone().any(|part| part.start <= relro.start && part.end() == relro.end())
    };
    match parts.iter().find(|part| part.kind == RELRO) {
        Some(relro) if !fits(relro) => Some("its read-only part ends in the middle of a page of 16 KB"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The start of a library with these parts: kind, start, size, alignment.
    fn library(parts: &[(u32, u64, u64, u64)]) -> Vec<u8> {
        let mut bytes = b"\x7fELF\x02\x01".to_vec();
        bytes.resize(64, 0);
        bytes[32] = 64;
        bytes[54] = 56;
        bytes[56] = parts.len() as u8;
        for (kind, start, size, align) in parts {
            bytes.extend(kind.to_le_bytes());
            bytes.extend([0; 12]);
            bytes.extend(start.to_le_bytes());
            bytes.extend([0; 16]);
            bytes.extend(size.to_le_bytes());
            bytes.extend(align.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn a_library_for_small_pages_is_found() {
        assert!(problem(&library(&[(LOAD, 0, 0x6000, 0x1000)])).is_some());
        assert_eq!(problem(&library(&[(LOAD, 0, 0x6000, 0x4000), (LOAD, 0x8000, 0x10, 0x10000)])), None);
    }

    #[test]
    fn the_read_only_part_ends_with_its_page_or_with_nothing_behind_it() {
        let with = |end: u64| library(&[(LOAD, 0x4000, 0x5000, 0x4000), (RELRO, 0x4000, end - 0x4000, 1)]);
        assert_eq!(problem(&with(0x8000)), None);
        assert_eq!(problem(&with(0x9000)), None);
        assert!(problem(&with(0x7000)).is_some());
    }

    #[test]
    fn libraries_for_32_bits_and_broken_files_are_left_alone() {
        assert_eq!(problem(b"\x7fELF\x01\x01 and more"), None);
        assert_eq!(problem(&library(&[(LOAD, 0, 1, 0x1000)])[..70]), None);
    }
}
