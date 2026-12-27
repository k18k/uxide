//! Takes the screens of `examples/tour` as they are, without its start and its tests, and
//! writes the attributes on them that its author would write.

use std::path::Path;

fn main() {
    let source = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../../examples/tour/src/lib.rs");
    println!("cargo::rerun-if-changed={source}");
    let code = std::fs::read_to_string(source).expect("the tour is there");
    let screens = code.split("#[uxide::main]").next().unwrap_or_default();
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
        screens = screens.replace(&usual, &format!("#[patch::component({kind})]\nfn {name}("));
    }
    let out = std::env::var("OUT_DIR").expect("Cargo sets it");
    std::fs::write(Path::new(&out).join("screens.rs"), screens).expect("the folder is there");
}
