//! The installer of an app, an `.msi` file. Everything that makes one is a part of Windows: `makecab`
//! packs the files, and the Windows Installer itself puts the tables together that are written here.
//!
//! It installs for one user, so nobody has to be an administrator. See
//! <https://learn.microsoft.com/windows/win32/msi/database-tables>.

use std::path::Path;
use std::process::Command;

use super::resources;
use crate::project::Project;
use crate::sha256;
use crate::util::{output, remove_folder};

/// What an installer says of an app.
struct About<'a> {
    id: &'a str,
    name: &'a str,
    developer: &'a str,
    version: &'a str,
    build: u32,
    /// For links that open the app.
    scheme: Option<&'a str>,
}

/// Writes the installer `to`, for the app that is in `folder` with the program `<file_name>.exe`.
pub fn write(project: &Project, folder: &Path, file_name: &str, to: &Path) -> Result<(), String> {
    let app = &project.config.app;
    let about = About {
        id: &app.id,
        name: &app.name,
        developer: project.config.windows.developer.as_deref().unwrap_or(&app.name),
        version: &app.version,
        build: app.build,
        scheme: app.scheme.as_deref(),
    };
    pack(&about, folder, file_name, &resources::icon_file(project)?, to)
}

/// The three numbers of a version that the Windows Installer compares.
fn numbers(version: &str) -> Result<String, String> {
    let mut parts = version.split(['.', '-', '+']).map(|part| part.parse::<u32>().unwrap_or(0));
    let mut next = || parts.next().unwrap_or(0);
    let (first, second, third) = (next(), next(), next());
    if first > 255 || second > 255 || third > 65535 {
        return Err(format!(
            "an installer for Windows takes versions up to 255.255.65535, and `version` in uxide.toml is {version}"
        ));
    }
    Ok(format!("{first}.{second}.{third}"))
}

/// An id made of a text, always the same one for the same text.
fn guid(of: &str) -> String {
    let hash = sha256::hex(of.as_bytes()).to_uppercase();
    // The version and the variant of an id that is made of a hash.
    format!("{{{}-{}-8{}-A{}-{}}}", &hash[..8], &hash[8..12], &hash[13..16], &hash[17..20], &hash[20..32])
}

/// One table as the Windows Installer reads it from a text: the columns with their types, how many of
/// them are the key, and the rows.
struct Table {
    name: &'static str,
    columns: &'static [(&'static str, &'static str)],
    keys: usize,
    rows: Vec<Vec<String>>,
}

impl Table {
    fn text(&self) -> String {
        let row = |cells: Vec<&str>| cells.join("\t") + "\r\n";
        let mut text = row(self.columns.iter().map(|(name, _)| *name).collect());
        text += &row(self.columns.iter().map(|(_, kind)| *kind).collect());
        let keys = self.columns[..self.keys].iter().map(|(name, _)| *name);
        // The number says that the text is in UTF-8.
        text += &row(["65001", self.name].into_iter().chain(keys).collect());
        for cells in &self.rows {
            debug_assert_eq!(cells.len(), self.columns.len(), "{}", self.name);
            let cells: Vec<_> = cells.iter().map(|cell| cell.replace(char::is_control, " ")).collect();
            text += &row(cells.iter().map(String::as_str).collect());
        }
        text
    }
}

fn row<const N: usize>(cells: [&str; N]) -> Vec<String> {
    cells.map(String::from).to_vec()
}

/// A text for a column where `[…]` stands for the value of a property.
fn plain(text: &str) -> String {
    let letter = |letter| match letter {
        '[' => r"[\[]".to_string(),
        ']' => r"[\]]".to_string(),
        other => other.to_string(),
    };
    text.chars().map(letter).collect()
}

/// The files of an app and the folders they are in.
#[derive(Default)]
struct Contents {
    /// The key of the folder, the name, the size and where the file is.
    files: Vec<(String, String, u64, std::path::PathBuf)>,
    /// The key, the one of the folder around it, and the name.
    folders: Vec<(String, String, String)>,
}

impl Contents {
    fn read(&mut self, folder: &Path, key: &str) -> Result<(), String> {
        let failed = |error| format!("could not read {}: {error}", folder.display());
        let mut entries: Vec<_> =
            std::fs::read_dir(folder).map_err(failed)?.collect::<Result<_, _>>().map_err(failed)?;
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            if path.is_dir() {
                let own = format!("Folder{}", self.folders.len() + 1);
                self.folders.push((own.clone(), key.to_string(), name));
                self.read(&path, &own)?;
            } else {
                let size = entry.metadata().map_err(failed)?.len();
                self.files.push((key.to_string(), name, size, path));
            }
        }
        Ok(())
    }
}

/// The key of the folder of the app, and the one of its program.
const APP: &str = "APPFOLDER";
const ICON: &str = "App.ico";
const CABINET: &str = "app.cab";
const TEXT: &str = "s72";
const MAY_BE_TEXT: &str = "S72";
const LONG: &str = "l255";
const MAY_BE_LONG: &str = "L255";
const NUMBER: &str = "i4";
const MAY_BE_NUMBER: &str = "I4";

/// `build` is different for everything that is inside, so that Windows sees two builds of one version
/// as two, and the later one takes the place of the other.
fn tables(about: &About, contents: &Contents, program: &str, build: &str) -> Result<Vec<Table>, String> {
    let version = numbers(about.version)?;
    let own = |what: &str| guid(&format!("uxide {what} {}", about.id));
    let upgrade = own("upgrade");
    // Old names of eight letters stand before the real ones, and nobody sees them.
    let short = |place: usize, name: &str| {
        let ending = Path::new(name).extension().map(|ending| ending.to_string_lossy().to_uppercase());
        let ending = ending.filter(|ending| ending.chars().all(|letter| letter.is_ascii_alphanumeric()));
        let ending = ending.map_or_else(String::new, |ending| format!(".{}", &ending[..ending.len().min(3)]));
        format!("F{place}{ending}|{name}")
    };
    const FOR_64_BITS: &str = "256";
    // The key is a value in the registry and not a file.
    const IN_REGISTRY: &str = "260";
    const OF_USER: &str = "1";

    let mut folders = vec![
        row(["TARGETDIR", "", "SourceDir"]),
        row(["LocalAppDataFolder", "TARGETDIR", "."]),
        row(["ProgramMenuFolder", "TARGETDIR", "."]),
        row(["ProgramsFolder", "LocalAppDataFolder", "Programs"]),
        row([APP, "ProgramsFolder", &format!("APP|{program}")]),
    ];
    for (place, (key, around, name)) in contents.folders.iter().enumerate() {
        folders.push(row([key, around, &format!("D{place}|{name}")]));
    }

    let (mut components, mut files, mut main) = (Vec::new(), Vec::new(), None);
    for (place, (folder, name, size, _)) in (1..).zip(&contents.files) {
        let (key, part) = (format!("File{place}"), format!("Part{place}"));
        let is_main = folder == APP && *name == format!("{program}.exe");
        if is_main {
            main = Some(key.clone());
        }
        // As it stands in the program itself.
        let file_version = if is_main { format!("{version}.{}", about.build & 0xffff) } else { String::new() };
        let language = if is_main { "0" } else { "" };
        components.push(row([&part, &own(&format!("{folder}/{name}")), folder, FOR_64_BITS, "", &key]));
        let (size, place) = (size.to_string(), place.to_string());
        let shown = short(files.len(), name);
        files.push(row([&key, &part, &shown, &size, &file_version, language, "", &place]));
    }
    let main = main.ok_or_else(|| format!("there is no {program}.exe in the app"))?;
    let last = files.len().to_string();

    let target = format!("[{APP}]{}.exe", plain(program));
    let kept = format!("Software\\{}", about.id);
    let known = format!("Software\\Classes\\AppUserModelId\\{}", about.id);
    components.push(row(["Menu", &own("menu"), APP, IN_REGISTRY, "", "Installed"]));
    let mut registry = vec![
        row(["Installed", OF_USER, &kept, "installed", "#1", "Menu"]),
        // `-` takes away what the app itself has written there at its start.
        row(["Known", OF_USER, &known, "-", "", "Menu"]),
    ];
    if let Some(scheme) = about.scheme {
        let place = format!("Software\\Classes\\{scheme}");
        let command = format!("\"{target}\" \"%1\"");
        components.push(row(["Links", &own("links"), APP, IN_REGISTRY, "", "Link"]));
        registry.extend([
            row(["Link", OF_USER, &place, "", &format!("URL:{}", plain(about.name)), "Links"]),
            row(["LinkMark", OF_USER, &place, "URL Protocol", "", "Links"]),
            row(["LinkCommand", OF_USER, &format!("{place}\\shell\\open\\command"), "", &command, "Links"]),
            row(["LinkEnd", OF_USER, &place, "-", "", "Links"]),
        ]);
    }
    let emptied = contents.folders.iter().map(|(key, ..)| key.as_str()).chain([APP]);
    const AT_THE_END: &str = "2";
    let emptied = emptied.map(|key| row([&format!("Empty{key}"), "Menu", "", key, AT_THE_END])).collect();
    let used = components.iter().map(|part| row(["App", &part[0]])).collect();

    // It replaces every older version, and the same one when it was built again.
    const REPLACED: &str = "769";
    const ONLY_FOUND: &str = "2";
    let newer = format!("A newer version of {} is already installed.", about.name);
    // Starts the program and does not wait for its end.
    const START: &str = "210";

    let steps = |steps: &[(&str, &str, u32)]| -> Vec<Vec<String>> {
        steps.iter().map(|(name, only_if, place)| row([name, only_if, &place.to_string()])).collect()
    };
    let steps_of = |name, rows| Table {
        name,
        columns: &[("Action", TEXT), ("Condition", "S255"), ("Sequence", "I2")],
        keys: 1,
        rows,
    };
    Ok(vec![
        Table {
            name: "Property",
            columns: &[("Property", TEXT), ("Value", "l0")],
            keys: 1,
            rows: vec![
                row(["ProductCode", &guid(&format!("uxide product {} {build}", about.id))]),
                row(["UpgradeCode", &upgrade]),
                row(["ProductName", about.name]),
                row(["ProductVersion", &version]),
                row(["ProductLanguage", "1033"]),
                row(["Manufacturer", about.developer]),
                row(["ARPPRODUCTICON", ICON]),
                row(["ARPNOMODIFY", "1"]),
                row(["SecureCustomProperties", "NEWERFOUND;OLDERFOUND"]),
                // Every file is written, whatever is there. Without it a file with the same version
                // counts as done, and then goes away together with the older app.
                row(["REINSTALLMODE", "amus"]),
            ],
        },
        Table {
            name: "Directory",
            columns: &[("Directory", TEXT), ("Directory_Parent", MAY_BE_TEXT), ("DefaultDir", LONG)],
            keys: 1,
            rows: folders,
        },
        Table {
            name: "Component",
            columns: &[
                ("Component", TEXT),
                ("ComponentId", "S38"),
                ("Directory_", TEXT),
                ("Attributes", "i2"),
                ("Condition", "S255"),
                ("KeyPath", MAY_BE_TEXT),
            ],
            keys: 1,
            rows: components,
        },
        Table {
            name: "Feature",
            columns: &[
                ("Feature", "s38"),
                ("Feature_Parent", "S38"),
                ("Title", "L64"),
                ("Description", MAY_BE_LONG),
                ("Display", "I2"),
                ("Level", "i2"),
                ("Directory_", MAY_BE_TEXT),
                ("Attributes", "i2"),
            ],
            keys: 1,
            rows: vec![row(["App", "", "", "", "0", "1", APP, "0"])],
        },
        Table { name: "FeatureComponents", columns: &[("Feature_", "s38"), ("Component_", TEXT)], keys: 2, rows: used },
        Table {
            name: "File",
            columns: &[
                ("File", TEXT),
                ("Component_", TEXT),
                ("FileName", LONG),
                ("FileSize", NUMBER),
                ("Version", MAY_BE_TEXT),
                ("Language", "S20"),
                ("Attributes", "I2"),
                ("Sequence", NUMBER),
            ],
            keys: 1,
            rows: files,
        },
        Table {
            name: "Media",
            columns: &[
                ("DiskId", "i2"),
                ("LastSequence", NUMBER),
                ("DiskPrompt", "L64"),
                ("Cabinet", "S255"),
                ("VolumeLabel", "S32"),
                ("Source", MAY_BE_TEXT),
            ],
            keys: 1,
            // `#` says that it is inside of this file.
            rows: vec![row(["1", &last, "", &format!("#{CABINET}"), "", ""])],
        },
        Table {
            name: "Registry",
            columns: &[
                ("Registry", TEXT),
                ("Root", "i2"),
                ("Key", LONG),
                ("Name", MAY_BE_LONG),
                ("Value", "L0"),
                ("Component_", TEXT),
            ],
            keys: 1,
            rows: registry,
        },
        Table {
            name: "RemoveFile",
            columns: &[
                ("FileKey", TEXT),
                ("Component_", TEXT),
                ("FileName", MAY_BE_LONG),
                ("DirProperty", TEXT),
                ("InstallMode", "i2"),
            ],
            keys: 1,
            rows: emptied,
        },
        Table {
            name: "Shortcut",
            columns: &[
                ("Shortcut", TEXT),
                ("Directory_", TEXT),
                ("Name", LONG),
                ("Component_", TEXT),
                ("Target", LONG),
                ("Arguments", "S255"),
                ("Description", MAY_BE_LONG),
                ("Hotkey", MAY_BE_NUMBER),
                ("Icon_", MAY_BE_TEXT),
                ("IconIndex", "I2"),
                ("ShowCmd", "I2"),
                ("WkDir", MAY_BE_TEXT),
            ],
            keys: 1,
            // Without an icon of its own it shows the one of the program.
            rows: vec![row([
                "Start",
                "ProgramMenuFolder",
                &format!("APP|{program}"),
                "Menu",
                &target,
                "",
                "",
                "",
                "",
                "",
                "",
                APP,
            ])],
        },
        // The picture itself is in the folder `Icon`, in a file with this name.
        Table { name: "Icon", columns: &[("Name", TEXT), ("Data", "v0")], keys: 1, rows: vec![row([ICON, ICON])] },
        Table {
            name: "Upgrade",
            columns: &[
                ("UpgradeCode", "s38"),
                ("VersionMin", "S20"),
                ("VersionMax", "S20"),
                ("Language", "S255"),
                ("Attributes", NUMBER),
                ("Remove", "S255"),
                ("ActionProperty", TEXT),
            ],
            keys: 5,
            rows: vec![
                row([&upgrade, "0.0.0", &version, "", REPLACED, "", "OLDERFOUND"]),
                row([&upgrade, &version, "", "", ONLY_FOUND, "", "NEWERFOUND"]),
            ],
        },
        Table {
            name: "LaunchCondition",
            columns: &[("Condition", "s255"), ("Description", LONG)],
            keys: 1,
            rows: vec![row(["NOT NEWERFOUND", &plain(&newer)])],
        },
        Table {
            name: "CustomAction",
            columns: &[("Action", TEXT), ("Type", "i2"), ("Source", MAY_BE_TEXT), ("Target", "S255")],
            keys: 1,
            rows: vec![row(["StartApp", START, &main, ""])],
        },
        steps_of(
            "InstallExecuteSequence",
            steps(&[
                ("FindRelatedProducts", "", 25),
                ("LaunchConditions", "", 100),
                ("ValidateProductID", "", 700),
                ("CostInitialize", "", 800),
                ("FileCost", "", 900),
                ("CostFinalize", "", 1000),
                ("MigrateFeatureStates", "", 1200),
                ("InstallValidate", "", 1400),
                ("InstallInitialize", "", 1500),
                // Here a mistake later on brings the older app back.
                ("RemoveExistingProducts", "", 1501),
                ("ProcessComponents", "", 1600),
                ("UnpublishFeatures", "", 1800),
                ("RemoveRegistryValues", "", 2600),
                ("RemoveShortcuts", "", 3200),
                ("RemoveFiles", "", 3500),
                ("InstallFiles", "", 4000),
                ("CreateShortcuts", "", 4500),
                ("WriteRegistryValues", "", 5000),
                ("RegisterUser", "", 6000),
                ("RegisterProduct", "", 6100),
                ("PublishFeatures", "", 6300),
                ("PublishProduct", "", 6400),
                ("InstallFinalize", "", 6600),
                // Only if somebody looks at it: not when a program installs it.
                ("StartApp", "NOT Installed AND UILevel >= 3", 6601),
            ]),
        ),
        steps_of(
            "InstallUISequence",
            steps(&[
                ("FindRelatedProducts", "", 25),
                ("LaunchConditions", "", 100),
                ("CostInitialize", "", 800),
                ("FileCost", "", 900),
                ("CostFinalize", "", 1000),
                ("ExecuteAction", "", 1300),
            ]),
        ),
        // Unpacks the files and installs nothing: `msiexec /a app.msi TARGETDIR=…`.
        steps_of(
            "AdminExecuteSequence",
            steps(&[
                ("CostInitialize", "", 800),
                ("FileCost", "", 900),
                ("CostFinalize", "", 1000),
                ("InstallValidate", "", 1400),
                ("InstallInitialize", "", 1500),
                ("InstallAdminPackage", "", 3900),
                ("InstallFiles", "", 4000),
                ("InstallFinalize", "", 6600),
            ]),
        ),
    ])
}

fn pack(about: &About, folder: &Path, program: &str, icon: &[u8], to: &Path) -> Result<(), String> {
    let work = to.with_extension("parts");
    remove_folder(&work)?;
    let packed = pack_in(&work, about, folder, program, icon, to);
    if packed.is_err() {
        // Half an installer must not look like one.
        let _ = std::fs::remove_file(to);
    }
    packed.and(remove_folder(&work))
}

fn pack_in(work: &Path, about: &About, folder: &Path, program: &str, icon: &[u8], to: &Path) -> Result<(), String> {
    let mut contents = Contents::default();
    contents.read(folder, APP)?;
    let save = |name: &str, bytes: &[u8]| {
        let path = work.join(name);
        let saved = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, bytes));
        saved.map_err(|error| format!("could not write {}: {error}", path.display()))
    };

    // `makecab` knows only the letters of this country, so it gets plain names, from here.
    let mut list = format!(
        ".Set Cabinet=on\r\n.Set Compress=on\r\n.Set CompressionType=LZX\r\n.Set CompressionMemory=21\r\n\
         .Set MaxDiskSize=0\r\n.Set DiskDirectoryTemplate=.\r\n.Set CabinetNameTemplate={CABINET}\r\n\
         .Set InfFileName=nul\r\n.Set RptFileName=nul\r\n"
    );
    let mut everything = format!("{} {} {}", about.version, about.build, about.name);
    for (place, (folder, name, _, path)) in (1..).zip(&contents.files) {
        let bytes = std::fs::read(path).map_err(|error| format!("could not read {}: {error}", path.display()))?;
        everything += &format!("\n{folder}/{name} {}", sha256::hex(&bytes));
        save(&format!("File{place}"), &bytes)?;
        list += &format!("File{place} File{place}\r\n");
    }
    let build = sha256::hex(everything.as_bytes());
    save("list.ddf", list.as_bytes())?;
    output(Command::new("makecab.exe").current_dir(work).env("TMP", ".").env("TEMP", ".").args(["/F", "list.ddf"]))?;

    save(&format!("tables/Icon/{ICON}"), icon)?;
    let mut names = Vec::new();
    for table in tables(about, &contents, program, &build)? {
        save(&format!("tables/{}.idt", table.name), table.text().as_bytes())?;
        names.push(table.name);
    }
    // First of all, or names in other letters are lost.
    save("tables/codepage.idt", b"\r\n\r\n65001\t_ForceCodepage\r\n")?;

    let script = "\
        $ErrorActionPreference = 'Stop'
        function Use($what, $kind, $name, $with) { $what.GetType().InvokeMember($name, $kind, $null, $what, $with) }
        $installer = New-Object -ComObject WindowsInstaller.Installer
        $create = 3
        $file = Use $installer InvokeMethod OpenDatabase @($env:UXIDE_MSI, $create)
        foreach ($table in @('codepage') + $env:UXIDE_TABLES.Split(' ')) {
            [void](Use $file InvokeMethod Import @(\"$env:UXIDE_PARTS\\tables\", \"$table.idt\"))
        }
        $view = Use $file InvokeMethod OpenView @('INSERT INTO `_Streams` (`Name`, `Data`) VALUES (?, ?)')
        $row = Use $installer InvokeMethod CreateRecord @(2)
        [void](Use $row SetProperty StringData @(1, $env:UXIDE_CABINET))
        [void](Use $row InvokeMethod SetStream @(2, \"$env:UXIDE_PARTS\\$env:UXIDE_CABINET\"))
        [void](Use $view InvokeMethod Execute @($row))
        [void](Use $view InvokeMethod Close @())
        $about = Use $file GetProperty SummaryInformation @(20)
        # The letters, title, subject, author, processor, id, version of the installer, and that it is
        # packed and needs no administrator.
        $all = @(1, 65001), @(2, 'Installation Database'), @(3, $env:UXIDE_NAME), @(4, $env:UXIDE_DEVELOPER),
            @(7, $env:UXIDE_KIND), @(9, $env:UXIDE_PACKAGE), @(14, 500), @(15, 10), @(18, 'uxide'), @(19, 2)
        foreach ($one in $all) { [void](Use $about SetProperty Property $one) }
        [void](Use $about InvokeMethod Persist @())
        [void](Use $file InvokeMethod Commit @())";
    let kind = if std::env::consts::ARCH == "aarch64" { "Arm64;1033" } else { "x64;1033" };
    let mut shell = Command::new("powershell.exe");
    shell.args(["-NoProfile", "-NonInteractive", "-Command", script]);
    shell.env("UXIDE_MSI", to).env("UXIDE_PARTS", work).env("UXIDE_TABLES", names.join(" "));
    shell.env("UXIDE_CABINET", CABINET).env("UXIDE_NAME", about.name).env("UXIDE_DEVELOPER", about.developer);
    shell.env("UXIDE_KIND", kind).env("UXIDE_PACKAGE", guid(&format!("uxide package {} {build}", about.id)));
    output(&mut shell).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_the_same_for_the_same_text() {
        let id = guid("uxide upgrade com.example.app");
        assert_eq!(id, guid("uxide upgrade com.example.app"));
        assert_ne!(id, guid("uxide upgrade com.example.other"));
        assert_eq!((id.len(), &id[14..16], &id[19..21]), (38, "-8", "-A"));
        // Windows finds the older version of every app by it, so it must never change.
        assert_eq!(id, "{FEB82D4D-151B-8A8E-A1BA-B4CB45F6134B}");
    }

    #[test]
    fn a_version_that_the_installer_does_not_take_is_explained() {
        assert_eq!(numbers("1.2.3-beta.4").unwrap(), "1.2.3");
        assert_eq!(numbers("3").unwrap(), "3.0.0");
        assert!(numbers("2026.1.0").unwrap_err().contains("2026.1.0"));
    }

    #[test]
    fn a_name_with_brackets_is_no_property() {
        assert_eq!(plain("Notes [beta]"), r"Notes [\[]beta[\]]");
    }

    #[cfg(windows)]
    #[test]
    fn an_installer_that_fails_leaves_nothing_behind() {
        let root = std::env::temp_dir().join(format!("uxide-no-msi-{}", std::process::id()));
        let folder = root.join("Notes");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("Notes.exe"), "program").unwrap();
        let about = About {
            id: "com.example.app",
            name: "Notes",
            developer: "Zoë",
            version: "2026.1.0",
            build: 4,
            scheme: None,
        };
        let packed = pack(&about, &folder, "Notes", &[0, 0, 1, 0, 0, 0], &root.join("app.msi"));
        let left: Vec<_> = std::fs::read_dir(&root).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(packed.unwrap_err().contains("255.255.65535"));
        assert_eq!(left, ["Notes"]);
    }

    /// Unpacks an installer with Windows itself, which installs nothing.
    #[cfg(windows)]
    #[test]
    fn an_installer_with_a_name_in_other_letters_has_every_file() {
        let root = std::env::temp_dir().join(format!("uxide-msi-{}", std::process::id()));
        let name = "メモ帳 ż";
        let folder = root.join(name);
        std::fs::create_dir_all(folder.join("assets/deep")).unwrap();
        std::fs::write(folder.join(format!("{name}.exe")), "program").unwrap();
        std::fs::write(folder.join("assets/deep/ąę 日本.txt"), "text").unwrap();
        let about = About {
            id: "com.example.app",
            name,
            developer: "Zoë",
            version: "1.2.3",
            build: 4,
            scheme: Some("example"),
        };
        let (file, out) = (root.join("app.msi"), root.join("out"));
        pack(&about, &folder, name, &[0, 0, 1, 0, 0, 0], &file).unwrap();
        let mut unpack = Command::new("msiexec.exe");
        unpack.arg("/a").arg(&file).arg("/qn").arg(format!("TARGETDIR={}", out.display()));
        let done = unpack.status().unwrap();
        let mut found = Contents::default();
        found.read(&out, APP).unwrap();
        let found: Vec<_> =
            found.files.iter().map(|(_, name, _, path)| (name.clone(), std::fs::read(path).unwrap())).collect();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(done.success(), "{done}");
        for (name, text) in [(format!("{name}.exe"), "program"), ("ąę 日本.txt".to_string(), "text")] {
            assert!(found.contains(&(name.clone(), text.into())), "{name} is not in {:?}", found.len());
        }
    }
}
