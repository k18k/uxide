//! The parts of the Xcode project that depend on the app: its folder of assets,
//! Swift packages and compiled frameworks.

use crate::project::{Ios, SwiftPackage};
use crate::template::Values;

/// Collects entries for the sections of `project.pbxproj`.
#[derive(Default)]
struct Parts {
    /// Names things: Xcode wants 24 hexadecimal digits, the same every time.
    count: usize,
    /// Definitions, each a line.
    objects: String,
    files: String,
    linked: String,
    copied: String,
    embedded: String,
    packages: String,
    products: String,
}

/// Text in quotes, as the format of the file wants it.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

impl Parts {
    /// Defines an object and returns its name.
    fn object(&mut self, contents: &str) -> String {
        self.count += 1;
        let id = format!("B{:023X}", self.count);
        self.objects.push_str(&format!("\t\t{id} = {{{contents} }};\n"));
        id
    }

    fn package(&mut self, package: &SwiftPackage) {
        let id = match (&package.url, &package.path) {
            (Some(url), _) => {
                let SwiftPackage { version, exact, branch, revision, .. } = package;
                let choices = [
                    (version, "upToNextMajorVersion", "minimumVersion"),
                    (exact, "exactVersion", "version"),
                    (branch, "branch", "branch"),
                    (revision, "revision", "revision"),
                ];
                let chosen = choices.into_iter().find_map(|(value, kind, key)| Some((value.as_ref()?, kind, key)));
                let requirement = chosen
                    .map_or(String::new(), |(value, kind, key)| format!("kind = {kind}; {key} = {}; ", quoted(value)));
                self.object(&format!(
                    "isa = XCRemoteSwiftPackageReference; repositoryURL = {}; requirement = {{{requirement}}};",
                    quoted(url)
                ))
            }
            (None, path) => {
                let path = path.as_ref().map(|path| path.display().to_string()).unwrap_or_default();
                self.object(&format!("isa = XCLocalSwiftPackageReference; relativePath = {};", quoted(&path)))
            }
        };
        self.packages.push_str(&format!("\t\t\t\t{id},\n"));
        for product in &package.products {
            let product = self.object(&format!(
                "isa = XCSwiftPackageProductDependency; package = {id}; productName = {};",
                quoted(product)
            ));
            self.products.push_str(&format!("\t\t\t\t{product},\n"));
            let build = self.object(&format!("isa = PBXBuildFile; productRef = {product};"));
            self.linked.push_str(&format!("\t\t\t\t{build},\n"));
        }
    }

    fn file(&mut self, path: &str, kind: &str) -> String {
        let tree = if path.starts_with('/') { "\"<absolute>\"" } else { "\"<group>\"" };
        let file = self.object(&format!(
            "isa = PBXFileReference; lastKnownFileType = {kind}; path = {}; sourceTree = {tree};",
            quoted(path)
        ));
        self.files.push_str(&format!("\t\t\t\t{file},\n"));
        file
    }
}

/// The values for the template of the project.
pub fn parts(ios: &Ios, packages: &[SwiftPackage], has_assets: bool) -> Values {
    let mut parts = Parts::default();
    if has_assets {
        // A folder as it is, unlike those that Xcode takes apart.
        let folder = parts.file("assets", "folder");
        let build = parts.object(&format!("isa = PBXBuildFile; fileRef = {folder};"));
        parts.copied.push_str(&format!("\t\t\t\t{build},\n"));
    }
    for framework in &ios.xcframeworks {
        let file = parts.file(&framework.path.display().to_string(), "wrapper.xcframework");
        let build = parts.object(&format!("isa = PBXBuildFile; fileRef = {file};"));
        parts.linked.push_str(&format!("\t\t\t\t{build},\n"));
        if framework.embed {
            let build = parts.object(&format!(
                "isa = PBXBuildFile; fileRef = {file}; settings = {{ATTRIBUTES = (CodeSignOnCopy, RemoveHeadersOnCopy, ); }};"
            ));
            parts.embedded.push_str(&format!("\t\t\t\t{build},\n"));
        }
    }
    for package in packages {
        parts.package(package);
    }
    let frameworks: String = ios.frameworks.iter().map(|name| format!(" -framework {name}")).collect();
    Values::from([
        ("ios_objects", parts.objects),
        ("ios_files", parts.files),
        ("ios_linked", parts.linked),
        ("ios_copied", parts.copied),
        ("ios_embedded", parts.embedded),
        ("ios_packages", parts.packages),
        ("ios_products", parts.products),
        ("ios_frameworks", frameworks),
    ])
}
