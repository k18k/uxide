//! Nobody runs this app. It names every native module, and the build puts each one that is named into it.

use uxide::notifications::Wake;
use uxide::prelude::*;

/// Written by scripts/native.sh from the first lines of the files in `modules/`.
const MODULES: &str = include_str!("modules.txt");

/// For the program that iOS starts for a message, which has Swift of its own.
#[uxide::wake]
fn wake() {
    Notifications::on_wake(async |_| Wake::AsSent);
}

#[component]
fn App() -> impl IntoView {
    ux! { Text { text: std::hint::black_box(MODULES) } }
}

#[uxide::main(ios, android)]
fn main() {
    wake();
    uxide::launch(App);
}
