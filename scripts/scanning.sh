#!/bin/bash
# Tries the reader of codes for Android with pictures of codes, without a phone.
# Needs the Android SDK and NDK. The slow checks of the week run it, see
# .github/workflows/weekly.yml.
set -euo pipefail
cd "$(dirname "$0")/.."
here="$PWD"

cargo build -q -p uxide-cli --locked
uxide="$PWD/${CARGO_TARGET_DIR:-target}/debug/uxide"
export CARGO_TARGET_DIR="$here/target/scanning"
app="$(mktemp -d)/scanning"
"$uxide" new "$app" > /dev/null
cat > "$app/src/lib.rs" <<'RUST'
use uxide::prelude::*;
use uxide::scanning::Scanner;

#[uxide::main(ios, android, web)]
fn main() {
    uxide::launch(|| ux! { Button { on_click: || Scanner::scan("").run(), "Scan" } });
}
RUST
(cd "$app" && "$uxide" build android)

# The app's own project compiles the check too, with the library as it is in the app.
android="$CARGO_TARGET_DIR/uxide/scanning/android"
mkdir -p "$android/app/src/test/java"
cp scripts/scanning/Check.kt "$android/app/src/test/java/"
(cd "$android" && ./gradlew --quiet --console=plain --init-script "$here/scripts/scanning/check.gradle" :app:checkCodes)
