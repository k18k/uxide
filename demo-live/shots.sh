#!/bin/bash
# The films and pictures of the phones on uxide.dev, recorded while the tests go through the steps: website/shots.
#     demo-live/shots.sh                both
#     demo-live/shots.sh ios|android    one of them
#     demo-live/shots.sh both 18 21     only these steps, and not the start
# It needs a Mac with Xcode, ffmpeg, cwebp and the command-line tools of Android with an image for Android 37. Both
# phones are its own, and it starts them itself, because their start is the first film.
set -euo pipefail
cd "$(dirname "$0")"
cargo build -q --manifest-path ../Cargo.toml -p uxide-cli --locked
uxide=$(cargo metadata --manifest-path ../Cargo.toml --format-version 1 --no-deps | python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')/debug/uxide
films=$PWD/target/films shots=$PWD/target/uxide/todos-test/screenshots
mkdir -p "$films"
app=dev.uxide.todos.uxidetest
# The name of the app is in the films.
export UXIDE_TEST_KEEPS_NAME=1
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
    bar() { xcrun simctl status_bar "$phone" override --time 9:41 --batteryState discharging --batteryLevel "$1" --cellularBars 4 --wifiBars 3; }
    bar 100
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
    [ -n "$steps" ] || record ios-boot.mov
    xcrun simctl bootstatus "$phone" >/dev/null
    sleep 6
    [ -n "$steps" ] || { kill -INT $recorder; wait $recorder || true; }
    # Somebody whose face it knows.
    xcrun simctl spawn "$phone" notifyutil -s com.apple.BiometricKit.enrollmentChanged 1
    xcrun simctl spawn "$phone" notifyutil -p com.apple.BiometricKit.enrollmentChanged
    "$uxide" test ios --device "$phone" --only allows_the_camera >>"$films/ios.txt" 2>&1
    # Step 18 needs what step 17 asks for.
    case " $steps " in "  " | *" 17 "*) ;; *) "$uxide" test ios --device "$phone" --only s17 >>"$films/ios.txt" 2>&1 ;; esac
    touch "$films/now"
    { until [ "$shots/ios/16-2.png" -nt "$films/now" ]; do sleep 0.2; done
      xcrun simctl spawn "$phone" notifyutil -p com.apple.BiometricKit_Sim.pearl.match; } &
    watcher=$!
    # Step 18: the message that a server would send through Apple.
    { until [ "$shots/ios/18-1.png" -nt "$films/now" ]; do sleep 0.2; done
      sleep 3
      xcrun simctl push "$phone" "$app" push.json; } >/dev/null 2>&1 &
    sender=$!
    # The recorder writes a picture when the next one comes, so what changes once would be missing: a battery that
    # nobody looks at keeps them coming.
    { while :; do
          for level in 99 100; do bar $level || exit 0; sleep 0.1; done
      done; } 2>/dev/null &
    beat=$!
    # In parts, as on Android. The recorder can lose a second early in a long film, so step 10 has one of its own.
    for part in $(parts s0 s1 s2 s10); do
        record "ios-$part.mov"
        "$uxide" test ios --device "$phone" --only "$part" >>"$films/ios.txt" 2>&1 || { cat "$films/ios.txt"; kill $watcher $sender; return 1; }
        # It leaves out what was last.
        sleep 3
        kill -INT $recorder
        wait $recorder || true
    done
    if [ -n "$steps" ]; then
        kill $beat $watcher $sender 2>/dev/null || true
        look "$phone"
        xcrun simctl shutdown "$phone"
        return
    fi
    # Step 5: the app keeps the list of its test, is closed and opened again.
    "$uxide" test ios --device "$phone" --only s05 >>"$films/ios.txt" 2>&1
    start() { SIMCTL_CHILD_STEP=5 xcrun simctl launch "$phone" "$app" >/dev/null; }
    xcrun simctl terminate "$phone" "$app" || true
    start
    sleep 3
    record ios-05.mov
    sleep 1.2
    xcrun simctl terminate "$phone" "$app"
    sleep 1.2
    start
    sleep 3
    kill -INT $recorder
    wait $recorder || true
    kill $beat
    look "$phone"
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
    # Step 5: the app keeps the list of its test, is closed and opened again.
    reopened() {
        "$uxide" test android --only s05 >>"$films/android.txt" 2>&1
        start() { shell "am start -n $app/dev.uxide.host.MainActivity --es uxide.env '{\"STEP\":\"5\"}'"; }
        shell am force-stop "$app"
        start
        sleep 3
        record android-05.webm
        sleep 1.2
        shell am force-stop "$app"
        sleep 1.2
        start
        sleep 3
        adb emu screenrecord stop >/dev/null
    }
    "$sdk/emulator/emulator" -avd "$phone" -no-snapshot -no-window -camera-back "videofile:$PWD/assets/camera.mp4" >"$films/emulator.txt" 2>&1 &
    until adb devices | grep -q '^emulator'; do sleep 0.3; done
    [ -n "$steps" ] || record android-boot.webm
    until [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; do sleep 0.5; done
    sleep 3
    shell wm dismiss-keyguard
    sleep 8
    [ -n "$steps" ] || adb emu screenrecord stop >/dev/null
    shell cmd uimode night no
    shell settings put system show_touches 1
    shell settings put global sysui_demo_allowed 1
    demo enter
    demo clock -e hhmm 0941
    demo notifications -e visible false
    demo battery -e level 100 -e plugged false
    demo network -e wifi show -e level 4 -e mobile show -e datatype none
    press() {
        adb shell uiautomator dump /sdcard/screen.xml >/dev/null
        shell input tap $(adb shell cat /sdcard/screen.xml | python3 -c '
import re, sys
found = re.search(rf"text=\"{sys.argv[1]}\"[^>]*bounds=\"\[(\d+),(\d+)\]\[(\d+),(\d+)\]", sys.stdin.read())
left, top, right, bottom = map(int, found.groups())
print((left + right) // 2, (top + bottom) // 2)' "$1")
        sleep 3
    }
    # A finger that it knows, and for that it needs a PIN.
    finger() {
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
    }
    # Left by a run that did not come to its end.
    shell locksettings clear --old 1111 || true
    case " ${steps:-16} " in *" 16 "*) finger ;; esac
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
    "$uxide" test android --only s11 >"$films/android.txt" 2>&1
    touch "$films/now"
    # Each test begins without permissions, and the camera is to be seen and not the question for it.
    { while sleep 0.3; do adb shell pm grant "$app" android.permission.CAMERA >/dev/null 2>&1 || true; done; } &
    grants=$!
    { until [ "$shots/android/16-2.png" -nt "$films/now" ]; do sleep 0.2; done
      adb emu finger touch 1; sleep 1; adb emu finger remove; } >/dev/null &
    watcher=$!
    # Step 17: what has come stands in the list at the top.
    { until [ "$shots/android/17-2.png" -nt "$films/now" ]; do sleep 0.2; done
      sleep 8.5
      adb shell cmd statusbar expand-notifications; sleep 3; adb shell cmd statusbar collapse; } >/dev/null &
    # Step 18: the message of a server, handed to the app as Firebase does it. An app may send to itself.
    { until [ "$shots/android/18-1.png" -nt "$films/now" ]; do sleep 0.2; done
      adb shell pm grant "$app" android.permission.POST_NOTIFICATIONS
      sleep 2
      adb shell run-as "$app" am broadcast --user 0 -a com.google.android.c2dm.intent.RECEIVE \
          -n "$app/com.google.firebase.iid.FirebaseInstanceIdReceiver" \
          --es todo 4 --es title "'Water plants'" --es google.message_id 1 --es from 1
      sleep 1.5
      adb shell cmd statusbar expand-notifications; sleep 7; adb shell cmd statusbar collapse; } >/dev/null &
    for part in $(parts s0 s1 s2); do
        record "android-$part.webm"
        "$uxide" test android --only "$part" >>"$films/android.txt" 2>&1 || { cat "$films/android.txt"; kill $grants $watcher; return 1; }
        adb emu screenrecord stop >/dev/null
    done
    kill $grants
    if [ -z "$steps" ]; then reopened; fi
    look "$(adb get-serialno)"
    shell settings put system show_touches 0
    demo exit
    shell locksettings clear --old 1111 || true
    trap - EXIT
    adb emu kill >/dev/null
}

which=${1:-both}
steps=${*:2}
# Step 21 a second time: saved line by line while the app runs.
look() { case " ${steps:-21} " in *" 21 "*) python3 hot.py "${FUNCNAME[1]}" "$uxide" "$1" ;; esac; }
# What is filmed in one go, by the beginning of the names of the tests.
parts() { if [ -n "$steps" ]; then printf 's%s ' $steps; else echo "$@"; fi; }
# One after the other: beside the emulator the recorder of the simulator loses seconds.
[ "$which" = android ] || ios
[ "$which" = ios ] || android
python3 cut.py "$which" $steps
