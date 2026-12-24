#!/bin/bash
# Plays a Uxide demo hands-free: creates a new app from a terminal in
# VS Code, runs it on iOS, Android and the web at once, then types the app
# step by step while the three screens follow.
#
#   demo/play.sh [demo] [folder]     defaults: gallery, ~/uxide-demo
#
# The demos are the folders beside this script with `steps` or an `app.rs` to
# make them from. Needs Python 3, `uxide` on PATH (cargo install --path crates/uxide-cli), an iOS simulator
# and an Android emulator. To record it, see record.sh.
set -eu

here="$(cd "$(dirname "$0")" && pwd)"
name="${1:-gallery}"
folder="${2:-$HOME/uxide-demo}"
app="$folder/$name"
id="com.example.$(printf %s "$name" | tr -d -)"
code="/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code"
adb="${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb"
# Seconds to look at the result after each step.
look="${UXIDE_DEMO_LOOK:-6}"
# Milliseconds per typed character.
pace="${UXIDE_DEMO_PACE:-7}"
# Where a new VS Code window opens: "x y width height", in points from the top left.
bounds="${UXIDE_DEMO_BOUNDS:-}"
# UXIDE_DEMO_TAPS=1 also taps through the app on the Android device.
taps="${UXIDE_DEMO_TAPS:-}"

# A demo kept as one annotated app: write its steps from it.
[ -f "$here/$name/app.rs" ] && python3 "$here/make-steps.py" "$name"
[ -d "$here/$name/steps" ] || { echo "no demo named $name" >&2; exit 1; }
command -v uxide >/dev/null || { echo "uxide is not on PATH: cargo install --path crates/uxide-cli" >&2; exit 1; }
printf '{"name": "%s", "pace": %s}\n' "$name" "$pace" > "$here/.demo"

# The editor's helpers stay quiet while the demo types, and do not compete
# with the builds.
mkdir -p "$folder/.vscode"
cp "$here/workspace-settings.json" "$folder/.vscode/settings.json"

# A window with the typist that is open already (and placed where it should
# be) is used as it is: it opens the folder, or starts over in it.
: > "$here/.log"
echo "$folder" > "$here/.open"
for _ in $(seq 1 40); do
  grep -qE "ready in $folder|reset" "$here/.log" && break
  sleep 0.5
done
# What the last take built is kept, so that this one does not compile the
# framework and its dependencies again; only the app is built anew.
cache="${TMPDIR:-/tmp}/uxide-demo-built-$name"
keep_built() {
  if [ -d "$app/target" ]; then
    rm -rf "$cache"
    mv "$app/target" "$cache"
    # Not what tells this script that the new take's app is running.
    rm -rf "$cache/uxide/$name/hot"
  fi
}

if grep -qE "ready in $folder|reset" "$here/.log"; then
  sleep 3
  keep_built
  rm -rf "$app"
else
  keep_built
  # Otherwise, a VS Code of its own for the demo: a separate profile with
  # settings made for a recording, and no extension but the typist.
  rm -rf "$app"
  profile="${TMPDIR:-/tmp}/uxide-demo-vscode"
  mkdir -p "$profile/data/User" "$profile/extensions"
  cp "$here/vscode-settings.json" "$profile/data/User/settings.json"
  if [ -n "$bounds" ]; then
    set -- $bounds
    mkdir -p "$profile/data/User/globalStorage"
    printf '{"windowsState":{"lastActiveWindow":{"folder":"file://%s","uiState":{"mode":1,"x":%s,"y":%s,"width":%s,"height":%s}},"openedWindows":[]}}' \
      "$folder" "$1" "$2" "$3" "$4" > "$profile/data/User/globalStorage/storage.json"
  fi
  rm -rf "$profile/extensions/uxide.uxide-demo-typist-0.1.0"
  ln -s "$here/typist" "$profile/extensions/uxide.uxide-demo-typist-0.1.0"
  BROWSER="${BROWSER:-}" "$code" --new-window --disable-workspace-trust --skip-welcome --skip-release-notes \
    --user-data-dir "$profile/data" --extensions-dir "$profile/extensions" "$folder" >/dev/null 2>&1 &
  until grep -q "ready in $folder" "$here/.log" 2>/dev/null; do sleep 0.5; done
  sleep 2
fi
[ -n "${UXIDE_DEMO_PREPARE:-}" ] && { echo "the window is open"; exit 0; }

echo "uxide new $name"
echo "$folder" > "$here/.terminal"
until [ -f "$app/src/lib.rs" ]; do sleep 0.5; done
[ -d "$cache" ] && mv "$cache" "$app/target"
sleep 2

echo "uxide run all --hot"
echo "$folder" > "$here/.terminal"
# Ready when the site answers, the Android app runs and iOS has loaded the app's code.
until curl -s -o /dev/null http://localhost:9000/ \
  && [ -f "$app/target/uxide/$name/android/app/build/outputs/apk/debug/app-debug.apk" ] \
  && [ -n "$("$adb" shell pidof "$id" 2>/dev/null)" ] \
  && ls "$app"/target/uxide/"$name"/hot/current >/dev/null 2>&1; do
  sleep 1
done
sleep "$look"

# What a demo's taps.sh may use to operate the app on the Android device.
# The place of the first element whose description matches: "left top right bottom".
place() {
  "$adb" shell uiautomator dump /sdcard/uxide-demo-ui.xml >/dev/null 2>&1 || return 0
  "$adb" shell cat /sdcard/uxide-demo-ui.xml | tr '>' '\n' | grep -- "$1" | head -1 \
    | sed -E 's/.*bounds="\[([0-9]+),([0-9]+)\]\[([0-9]+),([0-9]+)\]".*/\1 \2 \3 \4/'
}
# Taps the middle of that element; with a second argument, that share of its
# width from the left (0 to 100) instead of the middle.
tap() {
  set -- $(place "$1") "${2:-50}"
  [ $# -eq 5 ] && "$adb" shell input tap $(( $1 + ($3 - $1) * $5 / 100 )) $(( ($2 + $4) / 2 ))
  return 0
}
tap_at() { "$adb" shell input tap "$1" "$2"; }
key() { "$adb" shell input keyevent "$1"; }
write() { "$adb" shell input text "$1"; }
after_step() { :; }
[ -n "$taps" ] && [ -f "$here/$name/taps.sh" ] && . "$here/$name/taps.sh"

for step in "$here/$name"/steps/*; do
  step="$(basename "$step")"
  echo "typing $step"
  echo "$folder" > "$here/.next"
  until grep -q "saved $step" "$here/.log"; do sleep 0.5; done
  sleep "$look"
  after_step "$step" || true
done
echo "done"
