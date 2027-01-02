#!/bin/bash
# The pictures of the phones on uxide.dev, taken while the tests go through the steps: website/shots.
#     demo-live/shots.sh                both
#     demo-live/shots.sh ios|android    one of them
# It needs a Mac with Xcode, an Android emulator that runs, and cwebp. The simulator is one of its own, in
# English whatever this computer speaks.
set -euo pipefail
cd "$(dirname "$0")"
cargo build -q --manifest-path ../Cargo.toml -p uxide-cli --locked
uxide=$(cargo metadata --manifest-path ../Cargo.toml --format-version 1 --no-deps | python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')/debug/uxide
which=${1:-both}

if [ "$which" != android ]; then
    phone="Uxide tour"
    xcrun simctl list devices | grep -qF "$phone (" || {
        kind=$(xcrun simctl list devicetypes | grep -oE 'com\.apple\.CoreSimulator\.SimDeviceType\.iPhone-[0-9]+-Pro$|com\.apple\.CoreSimulator\.SimDeviceType\.iPhone-[0-9]+-Pro\b' | sort -V | tail -1)
        xcrun simctl create "$phone" "$kind" >/dev/null
    }
    xcrun simctl bootstatus "$phone" -b >/dev/null
    if ! xcrun simctl spawn "$phone" defaults read -g AppleLanguages 2>/dev/null | head -2 | grep -q en; then
        xcrun simctl spawn "$phone" defaults write -g AppleLanguages -array en-US
        xcrun simctl spawn "$phone" defaults write -g AppleLocale en_US
        xcrun simctl shutdown "$phone"
        xcrun simctl bootstatus "$phone" -b >/dev/null
    fi
    xcrun simctl ui "$phone" appearance light
    xcrun simctl status_bar "$phone" override --time 9:41 --batteryState discharging --batteryLevel 100 --cellularBars 4 --wifiBars 3
    # Somebody whose face it knows.
    xcrun simctl spawn "$phone" notifyutil -s com.apple.BiometricKit.enrollmentChanged 1
    xcrun simctl spawn "$phone" notifyutil -p com.apple.BiometricKit.enrollmentChanged
    "$uxide" test ios --device "$phone"
fi

if [ "$which" != ios ]; then
    shell() { adb shell "$@" >/dev/null; }
    demo() { shell am broadcast -a com.android.systemui.demo -e command "$@"; }
    shell cmd uimode night no
    shell settings put global sysui_demo_allowed 1
    demo enter
    demo clock -e hhmm 0941
    demo notifications -e visible false
    demo battery -e level 100 -e plugged false
    demo network -e wifi show -e level 4 -e mobile show -e datatype none
    trap 'demo exit' EXIT
    # Somebody to choose.
    if adb shell content query --uri content://com.android.contacts/contacts --projection display_name | grep -q "No result"; then
        number=0
        for person in "Ada Lovelace" "Alan Turing" "Grace Hopper"; do
            number=$((number + 1))
            shell content insert --uri content://com.android.contacts/raw_contacts --bind account_type:n: --bind account_name:n:
            id=$(adb shell content query --uri content://com.android.contacts/raw_contacts --projection _id | sed -nE 's/.*_id=([0-9]+).*/\1/p' | sort -n | tail -1)
            data="content insert --uri content://com.android.contacts/data --bind raw_contact_id:i:$id --bind mimetype:s:vnd.android.cursor.item"
            shell "$data/name --bind data1:s:'$person'"
            shell "$data/phone_v2 --bind data1:s:'+1 555 010$number'"
        done
    fi
    "$uxide" test android
fi

for system in ios android; do
    mkdir -p "../website/shots/$system"
    for picture in target/uxide/todos-test/screenshots/"$system"/*.png; do
        [ -f "$picture" ] || continue
        cwebp -quiet -q 82 -resize 360 0 "$picture" -o "../website/shots/$system/$(basename "$picture" .png).webp"
    done
done
du -sh ../website/shots
