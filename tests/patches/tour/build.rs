//! Takes the screens of `examples/tour` as they are, without its start and its tests, and
//! writes the attributes on them that its author would write.

use std::path::Path;

fn main() {
    let source = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../examples/tour/src/lib.rs");
    println!("cargo::rerun-if-changed={source}");
    let code = std::fs::read_to_string(source).expect("the tour is there");
    // Patches are not for Linux yet, so the slider for it stays away too.
    let screens = code.split("/// The same with a widget of GTK").next().unwrap_or_default();
    let of_linux = " else {\n                GtkSlider { value: step, min: 1.0, max: 1000000.0 }\n            }";
    assert!(screens.contains(of_linux), "the tour has another slider for Linux");
    let screens = screens.replace(of_linux, "").replace("#[component(not(gtk))]", "#[component]");
    let screens: Vec<&str> = screens.lines().filter(|line| !line.starts_with("//!")).collect();
    let mut screens = screens.join("\n");
    let kinds = [
        ("Posts", "patchable = \"tour\""),
        ("Account", "patchable = \"tour\""),
        ("Counter", "patchable = \"tour\""),
        ("StepSlider", "native"),
    ];
    for (name, kind) in kinds {
        let usual = format!("#[component]\nfn {name}(");
        assert!(screens.contains(&usual), "the tour has no component `{name}`");
        screens = screens.replace(&usual, &format!("#[component({kind})]\nfn {name}("));
    }
    let out = std::env::var("OUT_DIR").expect("Cargo sets it");
    std::fs::write(Path::new(&out).join("screens.rs"), screens).expect("the folder is there");
}
