#!/bin/bash
# Records the demo for real: starts a recording of one display, plays the
# demo, stops the recording.
#
#   demo/record.sh <display number> [demo] [output.mp4]
#
# Put the four windows on that display first (VS Code from
# `UXIDE_DEMO_PREPARE=1 demo/play.sh`, the iOS simulator, the Android
# emulator, a browser tab). The app that runs this needs macOS's Screen
# Recording permission. UXIDE_DEMO_BROWSER names the browser to use, for
# example "Safari"; the default browser otherwise.
set -eu

here="$(cd "$(dirname "$0")" && pwd)"
display="${1:?which display to record: 1, 2, …}"
name="${2:-gallery}"
output="${3:-$here/uxide-$name.mp4}"
id="com.example.$(printf %s "$name" | tr -d -)"
raw="${output%.*}-original.mov"
adb="${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb"

# The devices start without the app, on their home screens; the browser
# waits on a page that goes to the app once it is served.
xcrun simctl terminate booted "$id" 2>/dev/null || true
xcrun simctl uninstall booted "$id" 2>/dev/null || true
"$adb" uninstall "$id" >/dev/null 2>&1 || true
"$adb" shell input keyevent 3 || true
if [ -n "${UXIDE_DEMO_BROWSER:-}" ]; then
  open -a "$UXIDE_DEMO_BROWSER" "$here/waiting.html"
else
  open "$here/waiting.html"
fi
sleep 2

rm -f "$raw"
screencapture -v -x -D "$display" "$raw" &
recorder=$!
sleep 2

BROWSER=none UXIDE_DEMO_TAPS=1 "$here/play.sh" "$name" || true

sleep 2
kill -INT "$recorder"
wait "$recorder" 2>/dev/null || true
# The recorder's own file is kept as it is; the .mp4 beside it is the same
# picture at the same size, compressed lightly so it plays everywhere.
# The recording never has sound: none is recorded, none is copied, and both
# files are checked for it afterwards.
ffmpeg -y -loglevel error -i "$raw" -an -c:v libx264 -preset slow -crf 12 -pix_fmt yuv420p -movflags +faststart "$output"
for file in "$raw" "$output"; do
  if [ -n "$(ffprobe -v error -select_streams a -show_entries stream=index -of csv=p=0 "$file")" ]; then
    echo "removing the sound from $file"
    ffmpeg -y -loglevel error -i "$file" -an -c:v copy "$file.silent.${file##*.}" && mv "$file.silent.${file##*.}" "$file"
  fi
done
echo "recorded $output (original: $raw)"
