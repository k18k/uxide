"""The measurements on an Android phone or emulator, all through adb."""

import os
import pathlib
import re
import subprocess
import sys
import threading
import time
import zipfile

from common import (
    APPS, HERE, PORT, STRIP, WORK, Follow, changes, compressed, environment, forget_expo_builds, near, remove, run,
    say, summary, timed, zip_entries,
)

ACTIVITY = {"uxide": "dev.uxide.host.MainActivity", "expo": "dev.uxide.compare.expo.MainActivity"}
# The architectures that `uxide build android` compiles for. Expo gets the same.
ABIS = "arm64-v8a,armeabi-v7a,x86_64"


def sdk():
    home = pathlib.Path.home()
    places = [os.environ.get("ANDROID_HOME"), home / "Library/Android/sdk", home / "Android/Sdk"]
    for place in places:
        if place and (pathlib.Path(place) / "platform-tools").is_dir():
            return pathlib.Path(place)
    sys.exit("error: the Android SDK was not found: set ANDROID_HOME")


class Phone:
    def __init__(self, wanted):
        self.program = sdk() / "platform-tools/adb"
        listed = run([self.program, "devices"]).splitlines()[1:]
        ready = [line.split("\t")[0] for line in listed if line.endswith("\tdevice")]
        if wanted and wanted not in ready:
            sys.exit(f"error: {wanted} is not connected. Ready: {', '.join(ready) or 'none'}")
        if not wanted and len(ready) != 1:
            sys.exit(f"error: name one with --device. Ready: {', '.join(ready) or 'none'}")
        self.serial = wanted or ready[0]
        self.abi = self.shell("getprop ro.product.cpu.abi").strip()
        self.is_emulator = self.shell("getprop ro.kernel.qemu").strip() == "1" or self.serial.startswith("emulator-")

    def adb(self, *arguments, check=True):
        return run([self.program, "-s", self.serial, *arguments], check=check)

    def shell(self, script, check=False):
        return self.adb("shell", script, check=check)

    def about(self):
        def prop(name):
            return self.shell(f"getprop {name}").strip()

        memory = re.search(r"MemTotal:\s+(\d+)", self.shell("cat /proc/meminfo"))
        size = re.search(r"(\d+x\d+)", self.shell("wm size"))
        rate = re.search(r"(?:refreshRate|fps)[= ]([\d.]+)", self.shell("dumpsys display"))
        kind = "emulator" if self.is_emulator else f"{prop('ro.product.manufacturer')} {prop('ro.product.model')}"
        return (
            f"{kind}, Android {prop('ro.build.version.release')}, {self.abi}, "
            f"{round(int(memory[1]) / 2**20) if memory else '?'} GB, {size[1] if size else '?'}"
            f"{f', {float(rate[1]):.0f} Hz' if rate else ''}"
        )

    def wake(self):
        self.shell("input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard")

    def stop(self, app):
        self.shell(f"am force-stop {APPS[app]['id']}")

    def start(self, app):
        return self.shell(f"am start -W -n {APPS[app]['id']}/{ACTIVITY[app]}")

    def texts(self):
        """Every text on the screen, as a screen reader finds it."""
        found = self.shell("uiautomator dump /sdcard/compare.xml > /dev/null 2>&1; cat /sdcard/compare.xml")
        return re.findall(r'text="([^"]+)"', found)

    def ready_at(self, seconds=90):
        """The moment that the app has written on its screen, on the phone's clock."""
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            for text in self.texts():
                if found := re.fullmatch(r"Ready at (\d+)", text):
                    return int(found[1])
            time.sleep(1)
        sys.exit("error: the app never said that it is ready. Is the phone unlocked?")


# ---------------------------------------------------------------------------
# Builds and sizes
# ---------------------------------------------------------------------------


def built(app):
    if app == "uxide":
        return HERE / "uxide/target/uxide/compare/android/app/build/outputs/apk/release/app-release-unsigned.apk"
    return HERE / "expo/android/app/build/outputs/apk/release/app-release.apk"


def build(app, command, is_clean):
    """A release build as each documentation describes it. Returns the seconds."""
    folder = APPS[app]["folder"]
    # No Gradle that is running already: it would make the second build faster.
    env = environment(GRADLE_OPTS="-Dorg.gradle.daemon=false", ANDROID_HOME=sdk())
    if app == "uxide":
        if is_clean:
            remove(folder / "target")
        return timed([command, "build", "android"], folder, env)
    if is_clean:
        forget_expo_builds("android")
        env = environment(GRADLE_OPTS="-Dorg.gradle.daemon=false", ANDROID_HOME=sdk())
    seconds = timed(["npx", "--yes", "expo", "prebuild", "--platform", "android", "--no-install"], folder, env)
    gradle = ["./gradlew", ":app:assembleRelease", f"-PreactNativeArchitectures={ABIS}", "--console=plain"]
    return round(seconds + timed(gradle, folder / "android", env), 1)


def package(app, abi):
    """The app for one architecture, aligned and signed the same way for both."""
    tools = sorted((sdk() / "build-tools").iterdir(), key=lambda path: [int(n) for n in re.findall(r"\d+", path.name)])[-1]
    raw, aligned, ready = (WORK / f"{app}{end}.apk" for end in ("-raw", "-aligned", ""))
    WORK.mkdir(exist_ok=True)
    with zipfile.ZipFile(built(app)) as source, zipfile.ZipFile(raw, "w") as target:
        for info in source.infolist():
            is_other = info.filename.startswith("lib/") and not info.filename.startswith(f"lib/{abi}/")
            is_signature = re.fullmatch(r"META-INF/[^/]+\.(SF|RSA|EC|MF)", info.filename)
            if not is_other and not is_signature:
                target.writestr(info, source.read(info), info.compress_type)
    key = WORK / "key.jks"
    if not key.is_file():
        run(["keytool", "-genkeypair", "-keystore", key, "-storepass", "compare", "-keypass", "compare", "-alias", "compare",
             "-keyalg", "RSA", "-validity", "10000", "-dname", "CN=Compare"])
    run([tools / "zipalign", "-f", "-P", "16", "4", raw, aligned])
    run([tools / "apksigner", "sign", "--ks", key, "--ks-pass", "pass:compare", "--v4-signing-enabled", "false",
         "--out", ready, aligned])
    remove(raw, aligned)
    return ready


def sizes(app, abi):
    file = package(app, abi)
    entries = zip_entries(file)
    native = {name: len(data) for name, data in entries.items() if name.startswith("lib/")}
    return {"file": file.stat().st_size, "download": compressed(entries.values()), "native_libraries": sum(native.values())}


# ---------------------------------------------------------------------------
# On the phone
# ---------------------------------------------------------------------------


def install(phone, app):
    phone.adb("uninstall", APPS[app]["id"], check=False)
    phone.adb("install", WORK / f"{app}.apk")
    # Android notes which code an app uses, and compiles that when the phone is
    # idle. Use both apps for a minute and let it do so now, so that they are
    # measured as on a phone that has had them for some days.
    for _ in range(2):
        phone.stop(app)
        phone.start(app)
        time.sleep(4)
        phone.ready_at()
        fling(phone, 5)
        time.sleep(45)
    phone.shell("input keyevent KEYCODE_HOME")
    time.sleep(2)
    phone.stop(app)
    phone.shell(f"cmd package compile -m speed-profile -f {APPS[app]['id']}")
    state = re.search(rf"\[{re.escape(APPS[app]['id'])}\][\s\S]*?status=([\w-]+)", phone.shell("dumpsys package dexopt"))
    return state[1] if state else None


def installed_size(phone, app):
    path = phone.shell(f"pm path {APPS[app]['id']}").splitlines()[0].removeprefix("package:")
    listed = phone.shell(f"find {os.path.dirname(path)} -type f -exec stat -c %s {{}} +")
    return sum(int(line) for line in listed.split() if line.isdigit())


def fling(phone, times):
    width, height = map(int, re.findall(r"(\d+)x(\d+)", phone.shell("wm size"))[-1])
    x, low, high = width // 2, height * 3 // 4, height // 3
    phone.shell(f"for i in $(seq {times}); do input swipe {x} {low} {x} {high} 100; sleep 0.4; done")


def last_row(phone):
    rows = [int(text.split()[1]) for text in phone.texts() if re.fullmatch(r"Order \d+", text)]
    return max(rows, default=0)


def cold_start(phone, app):
    """From the moment the system is asked to open the app to the frame after
    the first picture of the list has loaded; and what Android itself calls the
    first frame, which may be empty."""
    phone.stop(app)
    phone.shell("input keyevent KEYCODE_HOME")
    time.sleep(2)
    said = phone.start(app)
    if "LaunchState: COLD" not in said and "LaunchState" in said:
        return None
    time.sleep(3)
    ready = phone.ready_at()
    log = phone.shell("logcat -d -v epoch -s ActivityTaskManager:I ActivityManager:I")
    asked = [line for line in log.splitlines() if "START u" in line and f"cmp={APPS[app]['id']}/" in line]
    if not asked:
        sys.exit("error: the log does not say when the app was opened")
    begun = float(asked[-1].split()[0]) * 1000
    frame = re.search(r"TotalTime: (\d+)", said)
    return {"ready": round(ready - begun), "first_frame": int(frame[1]) if frame else None}


def memory(phone, app):
    phone.stop(app)
    phone.start(app)
    time.sleep(60)
    said = phone.shell(f"dumpsys meminfo {APPS[app]['id']}")
    return {name.lower(): int(re.search(rf"TOTAL {name}:\s+(\d+)", said)[1]) * 1024 for name in ("PSS", "RSS")}


def scroll(phone, app):
    """Flings, always the same one, until the last of the 1,000 rows is there."""
    phone.stop(app)
    phone.start(app)
    time.sleep(4)
    phone.ready_at()
    phone.shell(f"dumpsys gfxinfo {APPS[app]['id']} reset")
    flings = row = 0
    while row < 1000 and flings < 200:
        fling(phone, 10)
        flings += 10
        time.sleep(1.5)
        row = last_row(phone)
    said = phone.shell(f"dumpsys gfxinfo {APPS[app]['id']}")

    def number(name):
        found = re.search(rf"{re.escape(name)}: (\d+)", said)
        return int(found[1]) if found else None

    frames, late = number("Total frames rendered"), number("Janky frames")
    return {
        "frames": frames,
        "late": late,
        "late_percent": round(late * 100 / frames, 2) if frames else None,
        "late_percent_legacy": round((number("Janky frames (legacy)") or 0) * 100 / frames, 2) if frames else None,
        **{f"p{part}": number(f"{part}th percentile") for part in (50, 90, 95, 99)},
        "flings": flings,
        "last_row": row,
    }


# ---------------------------------------------------------------------------
# From saving a file to seeing it
# ---------------------------------------------------------------------------


class Pixel:
    """Looks at one place of the screen all the time, on the phone itself."""

    def __init__(self, phone):
        width, height, data = self.picture(phone)
        x = width * 9 // 10
        rows = [y for y in range(0, height // 2, 4) if near(data[(y * width + x) * 4 :][:3], STRIP)]
        if not rows:
            sys.exit("error: the strip above the list is not on the screen")
        # The lower edge: React Native may show a banner over the upper part.
        place = 16 + (rows[len(rows) * 9 // 10] * width + x) * 4 + 1
        script = f"while true; do screencap | tail -c +{place} | head -c 3 | xxd -p; done"
        self.process = subprocess.Popen(
            [phone.program, "-s", phone.serial, "shell", script], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, text=True
        )
        self.rounds, self.color = 0, None
        self.began = time.monotonic()
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        for line in self.process.stdout:
            if len(line.strip()) == 6:
                self.rounds, self.color = self.rounds + 1, bytes.fromhex(line.strip())

    @staticmethod
    def picture(phone):
        raw = subprocess.run([phone.program, "-s", phone.serial, "exec-out", "screencap"], capture_output=True).stdout
        width, height = (int.from_bytes(raw[at : at + 4], "little") for at in (0, 4))
        # The header has 16 bytes, on older versions 12.
        return width, height, raw[len(raw) - width * height * 4 :]

    def wait(self, color, started, seconds=180):
        while time.monotonic() - started < seconds:
            if self.color and near(self.color, color):
                return round(time.monotonic() - started, 2)
            time.sleep(0.005)
        sys.exit(f"error: the change was not seen for {seconds} seconds")

    def stop(self):
        self.process.terminate()
        return round((time.monotonic() - self.began) / max(self.rounds, 1), 3)


def change(phone, app, command, count):
    """Each way to see a change without building anew: the seconds of each."""
    folder, found = APPS[app]["folder"], {}
    phone.adb("uninstall", APPS[app]["id"], check=False)
    if app == "uxide":
        for name, option in (("hot", "--hot"), ("watch", "--watch")):
            follow = Follow([command, "run", "android", option, "--device", phone.serial], folder, environment(ANDROID_HOME=sdk()))
            try:
                follow.wait_for(r"^Hot reload is on|^Watching for changes", 900)
                phone.ready_at()
                pixel = Pixel(phone)
                found[name] = changes(app, count, pixel.wait)
                found[f"{name}_precision"] = pixel.stop()
            finally:
                follow.stop()
        return found
    env = environment(ANDROID_HOME=sdk())
    run(["npx", "--yes", "expo", "prebuild", "--platform", "android", "--no-install"], folder, env)
    run(["./gradlew", ":app:assembleDebug", f"-PreactNativeArchitectures={phone.abi}", "--console=plain"], folder / "android", env)
    phone.adb("install", folder / "android/app/build/outputs/apk/debug/app-debug.apk")
    # With CI set, Metro does not look for changes.
    env.pop("CI")
    env["EXPO_OFFLINE"] = "1"
    metro = Follow(["npx", "--yes", "expo", "start", "--localhost", "--port", PORT], folder, env)
    try:
        metro.wait_for(r"Waiting on|Metro waiting", 120)
        phone.adb("reverse", f"tcp:{PORT}", f"tcp:{PORT}")
        # Android 17 asks the user first; `uxide run` does the same for its app.
        phone.shell(f"pm grant {APPS[app]['id']} android.permission.ACCESS_LOCAL_NETWORK")
        # "Debug server host" of the developer menu: otherwise it is port 8081.
        host = f'<map><string name="debug_http_host">localhost:{PORT}</string></map>'
        place = f"shared_prefs/{APPS[app]['id']}_preferences.xml"
        phone.shell(f"echo '{host}' | run-as {APPS[app]['id']} sh -c 'mkdir -p shared_prefs && cat > {place}'")
        phone.start(app)
        phone.ready_at(180)
        pixel = Pixel(phone)
        found["hot"] = changes(app, count, pixel.wait)
        found["hot_precision"] = pixel.stop()
    finally:
        phone.adb("reverse", "--remove", f"tcp:{PORT}", check=False)
        metro.stop()
    return found


def measure(options, command, load, results):
    phone = Phone(options.device)
    results["device"], results["is_real"] = phone.about(), not phone.is_emulator
    apps, wanted = options.apps, options.only
    say(f"Measuring on {results['device']}")
    phone.wake()

    for app in apps:
        entry = results["apps"].setdefault(app, {})
        if not options.skip_build:
            times = []
            for round_number in range(options.builds if "build" in wanted else 1):
                load.note()
                say(f"{APPS[app]['name']}: release build{f' {round_number + 1}' if options.builds > 1 else ''}")
                times.append(build(app, command, is_clean="build" in wanted))
            if "build" in wanted:
                entry["build"] = summary(times)
        entry["size"] = sizes(app, phone.abi)
    if {"start", "memory", "scroll", "size"} & set(wanted):
        for app in apps:
            say(f"{APPS[app]['name']}: installing")
            results["apps"][app]["compiled"] = install(phone, app)
            results["apps"][app]["size"]["installed"] = installed_size(phone, app)
    if "start" in wanted:
        found = {app: [] for app in apps}
        for number in range(options.starts):
            # In turns, so that a busy moment does not hit only one of them.
            for app in apps:
                load.note()
                found[app].append(cold_start(phone, app))
            say(f"Cold start {number + 1} of {options.starts}: {', '.join(str((found[app][-1] or {}).get('ready')) for app in apps)} ms")
        for app in apps:
            counted = [value for value in found[app] if value]
            results["apps"][app]["start"] = summary([value["ready"] for value in counted])
            results["apps"][app]["first_frame"] = summary([value["first_frame"] for value in counted])
    if "memory" in wanted:
        found = {app: [] for app in apps}
        for _ in range(options.rounds):
            for app in apps:
                load.note()
                say(f"{APPS[app]['name']}: a minute of rest, then the memory")
                found[app].append(memory(phone, app))
        for app in apps:
            for name in ("pss", "rss"):
                results["apps"][app][f"memory_{name}"] = summary([value[name] for value in found[app]])
    if "scroll" in wanted:
        found = {app: [] for app in apps}
        for _ in range(options.rounds):
            for app in apps:
                load.note()
                found[app].append(scroll(phone, app))
                say(f"{APPS[app]['name']}: {found[app][-1]['flings']} flings to row {found[app][-1]['last_row']}, {found[app][-1]['late_percent']} % late")
        for app in apps:
            results["apps"][app]["scroll"] = found[app]
    for app in apps:
        if "change" in wanted:
            load.note()
            say(f"{APPS[app]['name']}: from saving to seeing")
            results["apps"][app]["change"] = change(phone, app, command, options.changes)
        if not options.keep:
            phone.adb("uninstall", APPS[app]["id"], check=False)
