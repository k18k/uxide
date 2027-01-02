#!/bin/bash
# The films and pictures of the phones on uxide.dev, recorded while the tests go through the steps: website/shots.
#     demo-live/shots.sh                both
#     demo-live/shots.sh ios|android    one of them
# It needs a Mac with Xcode, ffmpeg, cwebp and the command-line tools of Android with an image for Android 37. Both
# phones are its own, and it starts them itself, because their start is the first film.
set -euo pipefail
cd "$(dirname "$0")"
cargo build -q --manifest-path ../Cargo.toml -p uxide-cli --locked
uxide=$(cargo metadata --manifest-path ../Cargo.toml --format-version 1 --no-deps | python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')/debug/uxide
films=$PWD/target/films shots=$PWD/target/uxide/todos-test/screenshots
mkdir -p "$films"
app=dev.uxide.todos.uxidetest
now() { python3 -c 'import time; print(time.time())'; }

ios() {
    local phone="Uxide tour" recorder
    xcrun simctl list devices | grep -qF "$phone (" || {
        kind=$(xcrun simctl list devicetypes | grep -oE 'com\.apple\.CoreSimulator\.SimDeviceType\.iPhone-[0-9]+-Pro\)' | tr -d ')' | sort -V | tail -1)
        xcrun simctl create "$phone" "$kind" >/dev/null
    }
    xcrun simctl bootstatus "$phone" -b >/dev/null
    xcrun simctl spawn "$phone" defaults write -g AppleLanguages -array en-US
    xcrun simctl spawn "$phone" defaults write -g AppleLocale en_US
    xcrun simctl ui "$phone" appearance light
    xcrun simctl status_bar "$phone" override --time 9:41 --batteryState discharging --batteryLevel 100 --cellularBars 4 --wifiBars 3
    # Built before, so that nothing else happens in the films.
    "$uxide" test ios --device "$phone" --only s13 >"$films/ios.txt" 2>&1
    # It would remember what was answered to its questions.
    xcrun simctl uninstall "$phone" "$app"
    xcrun simctl shutdown "$phone"

    record() {
        xcrun simctl io "$phone" recordVideo --codec h264 --force "$films/$1" 2>"$films/recorder.txt" &
        recorder=$!
        until grep -q "Recording started" "$films/recorder.txt"; do kill -0 $recorder || return 1; sleep 0.05; done
        now >"$films/$1.start"
    }
    xcrun simctl boot "$phone"
    record ios-boot.mov
    xcrun simctl bootstatus "$phone" >/dev/null
    sleep 6
    kill -INT $recorder
    wait $recorder || true
    # Somebody whose face it knows.
    xcrun simctl spawn "$phone" notifyutil -s com.apple.BiometricKit.enrollmentChanged 1
    xcrun simctl spawn "$phone" notifyutil -p com.apple.BiometricKit.enrollmentChanged
    touch "$films/now"
    { until [ "$shots/ios/16-2.png" -nt "$films/now" ]; do sleep 0.2; done
      xcrun simctl spawn "$phone" notifyutil -p com.apple.BiometricKit_Sim.pearl.match; } &
    watcher=$!
    record ios.mov
    "$uxide" test ios --device "$phone" >>"$films/ios.txt" 2>&1 || { cat "$films/ios.txt"; kill $watcher; return 1; }
    kill -INT $recorder
    wait $recorder || true
    xcrun simctl shutdown "$phone"
}

android() {
    local sdk=${ANDROID_HOME:-$HOME/Library/Android/sdk} phone=Uxide_tour watcher
    "$sdk/emulator/emulator" -list-avds | grep -qx "$phone" ||
        echo no | "$(ls "$sdk"/cmdline-tools/*/bin/avdmanager | head -1)" create avd -n "$phone" -d pixel_9 \
            -k "system-images;android-37.0;google_apis_playstore;arm64-v8a" >/dev/null
    adb devices | grep -q '^emulator' && { echo "error: stop the emulator that runs: its start is a film" >&2; return 1; }
    shell() { adb shell "$@" >/dev/null; }
    demo() { shell am broadcast -a com.android.systemui.demo -e command "$@"; }
    # The emulator takes three minutes at most, so each film is a recording of its own.
    record() {
        adb emu screenrecord start --size 720x1616 --bit-rate 6000000 --time-limit 175 "$films/$1" >/dev/null
        now >"$films/$1.start"
    }
    "$sdk/emulator/emulator" -avd "$phone" -no-snapshot -no-window -camera-back virtualscene >"$films/emulator.txt" 2>&1 &
    until adb devices | grep -q '^emulator'; do sleep 0.3; done
    record android-boot.webm
    until [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; do sleep 0.5; done
    sleep 3
    shell wm dismiss-keyguard
    sleep 8
    adb emu screenrecord stop >/dev/null
    shell cmd uimode night no
    shell settings put system show_touches 1
    shell settings put global sysui_demo_allowed 1
    demo enter
    demo clock -e hhmm 0941
    demo notifications -e visible false
    demo battery -e level 100 -e plugged false
    demo network -e wifi show -e level 4 -e mobile show -e datatype none
    # A finger that it knows, and for that it needs a PIN.
    press() {
        adb shell uiautomator dump /sdcard/screen.xml >/dev/null
        shell input tap $(adb shell cat /sdcard/screen.xml | python3 -c '
import re, sys
found = re.search(rf"text=\"{sys.argv[1]}\"[^>]*bounds=\"\[(\d+),(\d+)\]\[(\d+),(\d+)\]", sys.stdin.read())
left, top, right, bottom = map(int, found.groups())
print((left + right) // 2, (top + bottom) // 2)' "$1")
        sleep 3
    }
    shell locksettings set-pin 1111
    trap 'adb shell locksettings clear --old 1111 >/dev/null' EXIT
    shell am start -a android.settings.BIOMETRIC_ENROLL
    sleep 4
    shell input text 1111
    shell input keyevent ENTER
    sleep 4
    press MORE
    press "I AGREE"
    for _ in $(seq 14); do
        adb emu finger touch 1 >/dev/null
        sleep 0.6
        adb emu finger remove >/dev/null
        sleep 0.5
    done
    press DONE
    shell input keyevent HOME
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
    "$uxide" test android --only s13 >"$films/android.txt" 2>&1
    touch "$films/now"
    # Each test begins without permissions, and the camera is to be seen and not the question for it.
    { while sleep 0.3; do adb shell pm grant "$app" android.permission.CAMERA >/dev/null 2>&1 || true; done; } &
    grants=$!
    { until [ "$shots/android/16-2.png" -nt "$films/now" ]; do sleep 0.2; done
      adb emu finger touch 1; sleep 1; adb emu finger remove; } >/dev/null &
    watcher=$!
    record android.webm
    "$uxide" test android >>"$films/android.txt" 2>&1 || { cat "$films/android.txt"; kill $grants $watcher; return 1; }
    kill $grants
    adb emu screenrecord stop >/dev/null
    shell settings put system show_touches 0
    demo exit
    shell locksettings clear --old 1111
    trap - EXIT
    adb emu kill >/dev/null
}

which=${1:-both}
# Each in a shell of its own, at the same time.
(set -e; [ "$which" = android ] || ios) & one=$!
(set -e; [ "$which" = ios ] || android) & other=$!
wait $one
wait $other
python3 cut.py "$which"
