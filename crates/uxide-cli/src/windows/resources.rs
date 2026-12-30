//! What Windows shows of a program without starting it: its icon, name and version. They get into
//! the program as a file that a compiler for resources would make, which only Visual Studio has.

use crate::icons;
use crate::project::Project;
use crate::util::xml;

/// The sizes that the taskbar, the Start menu and folders show, also on screens with more dots.
const ICONS: [u32; 10] = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256];

const ICON: u16 = 3;
const GROUP_OF_ICONS: u16 = 14;
const VERSION: u16 = 16;
const MANIFEST: u16 = 24;

/// The languages do not matter: there is one of each.
const ANY_LANGUAGE: u16 = 0;

fn align(bytes: &mut Vec<u8>) {
    bytes.resize(bytes.len().next_multiple_of(4), 0);
}

fn wide(text: &str) -> impl Iterator<Item = u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes)
}

/// See <https://learn.microsoft.com/windows/win32/menurc/resourceheader>.
fn add(file: &mut Vec<u8>, kind: u16, id: u16, contents: &[u8]) {
    const HEAD: u32 = 32;
    file.extend((contents.len() as u32).to_le_bytes());
    file.extend(HEAD.to_le_bytes());
    for half in [0xffff, kind, 0xffff, id, 0, 0, 0, ANY_LANGUAGE, 0, 0, 0, 0] {
        file.extend(half.to_le_bytes());
    }
    file.extend(contents);
    align(file);
}

/// A part of what the tab Details of a file shows, with the parts in it. See
/// <https://learn.microsoft.com/windows/win32/menurc/vs-versioninfo>.
fn part(key: &str, value: &[u8], is_text: bool, inside: &[Vec<u8>]) -> Vec<u8> {
    let mut part = vec![0; 2];
    // Texts are counted in letters.
    let length = if is_text { value.len() / 2 } else { value.len() };
    part.extend((length as u16).to_le_bytes());
    part.extend(u16::from(is_text).to_le_bytes());
    part.extend(wide(key));
    align(&mut part);
    part.extend(value);
    for one in inside {
        align(&mut part);
        part.extend(one);
    }
    let length = part.len() as u16;
    part[..2].copy_from_slice(&length.to_le_bytes());
    part
}

fn version(project: &Project) -> Vec<u8> {
    let app = &project.config.app;
    let mut numbers = app.version.split(['.', '-', '+']).map(|part| part.parse::<u16>().unwrap_or(0));
    let mut next = || u32::from(numbers.next().unwrap_or(0));
    let (high, low) = (next() << 16 | next(), next() << 16 | app.build & 0xffff);
    const ALL_FLAGS: u32 = 0x3f;
    const WINDOWS: u32 = 0x4_0004;
    const PROGRAM: u32 = 1;
    let fixed = [0xfeef_04bd, 0x1_0000, high, low, high, low, ALL_FLAGS, 0, WINDOWS, PROGRAM, 0, 0, 0];
    let fixed: Vec<u8> = fixed.into_iter().flat_map(u32::to_le_bytes).collect();

    let company = project.config.windows.developer.as_deref().unwrap_or(&app.name);
    // Windows shows the description as the name of the program.
    let texts = [
        ("CompanyName", company),
        ("FileDescription", &app.name),
        ("FileVersion", &app.version),
        ("ProductName", &app.name),
        ("ProductVersion", &app.version),
    ];
    let texts: Vec<_> = texts.iter().map(|(key, text)| part(key, &wide(text).collect::<Vec<_>>(), true, &[])).collect();
    // No language, in Unicode.
    let texts = part("StringFileInfo", &[], true, &[part("000004b0", &[], true, &texts)]);
    let languages = part("VarFileInfo", &[], true, &[part("Translation", &[0, 0, 0xb0, 4], false, &[])]);
    part("VS_VERSION_INFO", &fixed, false, &[texts, languages])
}

/// Says that the program knows Windows 11, screens of any density and long paths.
fn manifest(project: &Project) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="{}" version="1.0.0.0"/>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
    <supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}"/>
  </application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
  </windowsSettings></application>
</assembly>
"#,
        xml(&project.config.app.id)
    )
}

/// The icon as a file of its own, with a picture for every size.
pub fn icon_file(project: &Project) -> Result<Vec<u8>, String> {
    let icon = icons::load(project)?;
    let pictures = ICONS.iter().map(|size| icons::picture(&icon, *size)).collect::<Result<Vec<_>, _>>()?;
    let mut file: Vec<u8> = [0, 1, ICONS.len() as u16].into_iter().flat_map(u16::to_le_bytes).collect();
    let mut place = file.len() + ICONS.len() * 16;
    for (size, picture) in ICONS.iter().zip(&pictures) {
        // 256 does not fit and is written as 0.
        file.extend([*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]);
        file.extend((picture.len() as u32).to_le_bytes());
        file.extend((place as u32).to_le_bytes());
        place += picture.len();
    }
    pictures.iter().for_each(|picture| file.extend(picture.iter()));
    Ok(file)
}

/// The file with everything, for the linker.
pub fn of(project: &Project) -> Result<Vec<u8>, String> {
    let mut file = Vec::new();
    // Marks the format, which has more than 16 bits.
    add(&mut file, 0, 0, &[]);
    let icon = icons::load(project)?;
    let mut group: Vec<u8> = [0, 1, ICONS.len() as u16].into_iter().flat_map(u16::to_le_bytes).collect();
    for (id, size) in (1..).zip(ICONS) {
        let picture = icons::picture(&icon, size)?;
        // 256 does not fit and is written as 0.
        group.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        group.extend((picture.len() as u32).to_le_bytes());
        group.extend(u16::to_le_bytes(id));
        add(&mut file, ICON, id, &picture);
    }
    add(&mut file, GROUP_OF_ICONS, 1, &group);
    add(&mut file, VERSION, 1, &version(project));
    add(&mut file, MANIFEST, 1, manifest(project).as_bytes());
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_begin_at_multiples_of_four_and_count_their_bytes() {
        let inside = part("ab", &wide("xyz").collect::<Vec<_>>(), true, &[]);
        // Six numbers, three letters with a zero, and four with a zero.
        assert_eq!((inside.len(), inside[0], inside[2], inside[4]), (20, 20, 4, 1));
        let whole = part("k", &[1, 2], false, &[inside.clone(), inside]);
        assert_eq!(usize::from(whole[0]), whole.len());
        assert_eq!(whole.len(), 12 + 4 + 20 + 20);
    }
}
