//! Writes the functions of Windows and WinUI 3 that are listed in `filter.txt` as Rust. On Windows,
//! in the folder of the repository:
//!
//! ```powershell
//! $runtime = Get-AppxPackage Microsoft.WindowsAppRuntime.2 | Where-Object Architecture -eq X64 | Sort-Object Version | Select-Object -Last 1
//! cargo run --manifest-path scripts/windows-bindings/Cargo.toml -- $runtime.InstallLocation
//! ```

use std::path::Path;

/// The parts of the Windows App SDK that the backend can call.
const METADATA: [&str; 5] = [
    "Microsoft.Foundation.winmd",
    "Microsoft.Graphics.winmd",
    "Microsoft.UI.winmd",
    "Microsoft.UI.Text.winmd",
    "Microsoft.UI.Xaml.winmd",
];

fn main() {
    let runtime = std::env::args().nth(1).expect("the folder of the Windows App Runtime, see src/main.rs");
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    windows_bindgen::builder()
        .input_default()
        .inputs(METADATA.map(|file| Path::new(&runtime).join(file)))
        // Uxide has a panel, an application and what a screen reader hears of its own.
        .composes([
            "Microsoft.UI.Xaml.Controls.Panel",
            "Microsoft.UI.Xaml.Application",
            "Microsoft.UI.Xaml.Automation.Peers.FrameworkElementAutomationPeer",
        ])
        .implements([
            "Microsoft.UI.Xaml.IFrameworkElementOverrides",
            "Microsoft.UI.Xaml.IUIElementOverrides",
            "Microsoft.UI.Xaml.IApplicationOverrides",
            "Microsoft.UI.Xaml.Automation.Peers.IAutomationPeerOverrides",
            "Microsoft.UI.Xaml.Automation.Provider.IInvokeProvider",
            "Microsoft.UI.Xaml.Automation.Provider.IToggleProvider",
            "Microsoft.UI.Xaml.Markup.IXamlMetadataProvider",
            "Microsoft.UI.Xaml.IElementFactory",
        ])
        .filter_file(here.join("filter.txt"))
        .output(here.join("../../crates/uxide/src/windows/bindings.rs"))
        .rustfmt("max_width=120")
        .write();
}
