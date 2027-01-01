#!/bin/bash
# Compiles the Swift and Kotlin of every module and of the generated projects, for an iPhone and for Android,
# without a device. Cargo and Clippy look only at the Rust half, and an app has only the modules that it uses.
#
#     scripts/native.sh [ios] [android]
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
targets=("$@")
[ ${#targets[@]} -gt 0 ] || targets=(ios android)

cargo build -q -p uxide-cli --locked
# The first line of each file says for which modules it is.
grep -h '^// For: ' modules/*/ios/*.swift modules/*/android/*.kt | sed 's|^// For: ||' | tr ' ' '\n' | sort -u > tests/native/src/modules.txt
cd tests/native
log=$(mktemp -d)
for target in "${targets[@]}"; do
    options=()
    # One processor is enough: the Kotlin is the same for all.
    [ "$target" = android ] && options=(--arch arm64-v8a)
    "$root/target/debug/uxide" build "$target" ${options[@]+"${options[@]}"} > "$log/$target" 2>&1 \
        || { cat "$log/$target"; echo "error: the modules do not compile for $target" >&2; exit 1; }
done

# A module that the build has left out would not have been compiled.
missing=0
for target in "${targets[@]}"; do
    case "$target" in
        ios) files=("$root"/modules/*/ios/*.swift) place=target/uxide/native_app/ios/App/Modules ;;
        *) files=("$root"/modules/*/android/*.kt) place=target/uxide/native_app/android/app/src/main/java/dev/uxide ;;
    esac
    for file in "${files[@]}"; do
        cmp -s "$file" "$place/$(basename "$file")" || { echo "error: $(basename "$file") is not in the app for $target" >&2; missing=1; }
    done
done
[ $missing = 0 ] || exit 1
echo "Every module compiles for: ${targets[*]}"
