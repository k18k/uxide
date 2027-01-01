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
    phases: String,
    dependencies: String,
    targets: String,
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

    /// The program inside of the app that iOS starts for a message of a server. `settings` are those that
    /// it shares with the app, and `shared` those of a debug build and of a release whose code is in one place for both.
    fn waking(&mut self, settings: &str, shared: &[String; 2]) {
        let folder = self.object("isa = PBXFileSystemSynchronizedRootGroup; path = Wake; sourceTree = \"<group>\";");
        self.files.push_str(&format!("\t\t\t\t{folder},\n"));
        let product = self.object(
            "isa = PBXFileReference; explicitFileType = \"wrapper.app-extension\"; includeInIndex = 0; \
             path = Wake.appex; sourceTree = BUILT_PRODUCTS_DIR;",
        );
        self.files.push_str(&format!("\t\t\t\t{product},\n"));
        let phase = |kind: &str| {
            format!("isa = {kind}; buildActionMask = 2147483647; files = ( ); runOnlyForDeploymentPostprocessing = 0;")
        };
        let sources = self.object(&phase("PBXSourcesBuildPhase"));
        let frameworks = self.object(&phase("PBXFrameworksBuildPhase"));
        // It is linked before the app, so it cannot wait for the script of that one.
        let script = self.object(&format!(
            "{} alwaysOutOfDate = 1; name = \"Build Rust\"; shellPath = /bin/sh; shellScript = {};",
            phase("PBXShellScriptBuildPhase"),
            quoted("\"$SRCROOT/build-rust.sh\"")
        ));
        let [debug, release] = [("Debug", "debug", &shared[0]), ("Release", "release", &shared[1])].map(|(name, profile, code)| {
            self.object(&format!(
                "isa = XCBuildConfiguration; name = {name}; buildSettings = {{ \
                 APPLICATION_EXTENSION_API_ONLY = YES; SWIFT_ACTIVE_COMPILATION_CONDITIONS = UXIDE_WAKE; CODE_SIGN_STYLE = Automatic; DEAD_CODE_STRIPPING = YES; \
                 CODE_SIGN_ENTITLEMENTS = Wake.entitlements; GENERATE_INFOPLIST_FILE = NO; \
                 INFOPLIST_FILE = \"Wake-Info.plist\"; PRODUCT_NAME = Wake; SKIP_INSTALL = YES; \
                 SWIFT_OBJC_BRIDGING_HEADER = \"App/App-Bridging-Header.h\"; SWIFT_VERSION = 5.0; \
                 LD_EXPORT_SYMBOLS = NO; LD_RUNPATH_SEARCH_PATHS = \"@executable_path/../../Frameworks\"; \
                 ENABLE_USER_SCRIPT_SANDBOXING = NO; ENABLE_DEBUG_DYLIB = NO; ENABLE_PREVIEWS = NO; DEPLOYMENT_POSTPROCESSING = YES; \
                 STRIP_STYLE = all; RUST_PROFILE = {profile}; {settings}{code} }};"
            ))
        });
        let list = self.object(&format!(
            "isa = XCConfigurationList; buildConfigurations = ( {debug}, {release}, ); \
             defaultConfigurationIsVisible = 0; defaultConfigurationName = Release;"
        ));
        let target = self.object(&format!(
            "isa = PBXNativeTarget; buildConfigurationList = {list}; buildPhases = ( {script}, {sources}, {frameworks}, ); \
             buildRules = ( ); dependencies = ( ); fileSystemSynchronizedGroups = ( {folder}, ); name = Wake; \
             productName = Wake; productReference = {product}; productType = \"com.apple.product-type.app-extension\";"
        ));
        self.targets.push_str(&format!("\t\t\t\t{target},\n"));
        let copied = self.object(&format!(
            "isa = PBXBuildFile; fileRef = {product}; settings = {{ATTRIBUTES = (RemoveHeadersOnCopy, ); }};"
        ));
        let embed = self.object(&format!(
            "isa = PBXCopyFilesBuildPhase; buildActionMask = 2147483647; dstPath = \"\"; dstSubfolderSpec = 13; \
             files = ( {copied}, ); name = \"Embed Wake\"; runOnlyForDeploymentPostprocessing = 0;"
        ));
        self.phases.push_str(&format!("\t\t\t\t{embed},\n"));
        if !shared[1].is_empty() {
            let embed = self.object(&format!(
                "{} alwaysOutOfDate = 1; name = \"Embed Shared\"; shellPath = /bin/sh; shellScript = {};",
                phase("PBXShellScriptBuildPhase"),
                quoted("\"$SRCROOT/build-rust.sh\" embed")
            ));
            self.phases.push_str(&format!("\t\t\t\t{embed},\n"));
        }
        let proxy = self.object(&format!(
            "isa = PBXContainerItemProxy; containerPortal = A10000000000000000000009; proxyType = 1; \
             remoteGlobalIDString = {target}; remoteInfo = Wake;"
        ));
        let dependency = self.object(&format!("isa = PBXTargetDependency; target = {target}; targetProxy = {proxy};"));
        self.dependencies.push_str(&format!("\t\t\t\t{dependency},\n"));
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

/// The values for the template of the project. `waking` has the settings of the program for messages of a
/// server, if the app has one, and those of a debug build and of a release that share their code with it.
pub fn parts(ios: &Ios, packages: &[SwiftPackage], has_assets: bool, waking: Option<(&str, &[String; 2])>) -> Values {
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
    if let Some((settings, shared)) = waking {
        parts.waking(settings, shared);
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
        ("ios_phases", parts.phases),
        ("ios_dependencies", parts.dependencies),
        ("ios_targets", parts.targets),
        ("ios_frameworks", frameworks),
    ])
}
