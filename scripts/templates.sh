#!/bin/bash
# Creates an app from every template of `uxide new`, and tests and lints it.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build -q -p uxide-cli --locked
uxide="$PWD/${CARGO_TARGET_DIR:-target}/debug/uxide"
export CARGO_TARGET_DIR="$PWD/target/templates"
apps=$(mktemp -d)
for template in tabs sign-in server; do
    printf '\n== uxide new --template %s\n' "$template"
    "$uxide" new "$apps/$template-app" --template "$template" > /dev/null
    (
        cd "$apps/$template-app"
        cargo test -q
        cargo clippy -q --all-targets -- -D warnings
        "$uxide" fmt --check
    )
done
