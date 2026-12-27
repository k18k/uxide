"""What the measurements on both platforms share."""

import json
import os
import pathlib
import platform
import re
import shutil
import signal
import statistics
import subprocess
import sys
import threading
import time
import zipfile
import zlib

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
WORK = HERE / "work"
PORT = 8099  # of Metro: 8081 may be taken by another project.

APPS = {
    "uxide": {"name": "Uxide", "id": "dev.uxide.compare.uxide", "label": "Compare U", "folder": HERE / "uxide"},
    "expo": {"name": "Expo", "id": "dev.uxide.compare.expo", "label": "Compare E", "folder": HERE / "expo"},
}
# What the strip becomes, one after the other: each far from the one before.
COLORS = [(200, 40, 60), (40, 80, 200), (200, 140, 20), (120, 40, 160)]
# The color of the strip above the list, and the line that sets it in each app.
STRIP = (0x0F, 0x76, 0x6E)
STRIP_LINE = {
    "uxide": (HERE / "uxide/src/lib.rs", "background: Color::hex(STRIP)", "background: Color::hex(0x{:02X}{:02X}{:02X})"),
    "expo": (HERE / "expo/src/app/index.tsx", "backgroundColor: STRIP", "backgroundColor: '#{:02X}{:02X}{:02X}'"),
}


def say(text):
    print(f"[{time.strftime('%H:%M:%S')}] {text}", flush=True)


def environment(**more):
    """For every command: no telemetry, no questions, caches of our own."""
    temporary = WORK / "tmp"
    temporary.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, EXPO_NO_TELEMETRY="1", CI="1", LANG="en_US.UTF-8", TMPDIR=f"{temporary}/")
    env.update({key: str(value) for key, value in more.items()})
    return env


def run(command, folder=HERE, env=None, check=True, quiet=True):
    """Runs a command and returns what it printed."""
    result = subprocess.run(
        [str(part) for part in command],
        cwd=folder,
        env=env or environment(),
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE if quiet else None,
        stderr=subprocess.STDOUT if quiet else None,
        text=True,
        errors="replace",
    )
    if check and result.returncode != 0:
        output = (result.stdout or "")[-6000:]
        sys.exit(f"{output}\nerror: failed: {' '.join(str(part) for part in command)}")
    return result.stdout or ""


def timed(command, folder, env=None):
    started = time.monotonic()
    run(command, folder, env)
    return round(time.monotonic() - started, 1)


def remove(*paths):
    for path in paths:
        if path.is_dir() and not path.is_symlink():
            shutil.rmtree(path)
        elif path.exists():
            path.unlink()


def uxide():
    """The command of this checkout, compiled if needed."""
    run(["cargo", "build", "-q", "--release", "-p", "uxide-cli", "--locked"], ROOT)
    target = pathlib.Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
    return target / "release/uxide"


def prepare(apps):
    """Pictures and packages: nothing of it counts as a part of a build."""
    run([sys.executable, HERE / "pictures.py"])
    if "expo" in apps:
        folder = APPS["expo"]["folder"]
        lock, done = folder / "package-lock.json", folder / "node_modules/.package-lock.json"
        if not done.is_file() or done.stat().st_mtime < lock.stat().st_mtime:
            say("Installing the packages of the Expo app (once)")
            run(["npm", "ci", "--no-audit", "--no-fund"], folder)


def forget_expo_builds(platform_name):
    """What building leaves behind in the Expo app, also inside its packages."""
    folder = APPS["expo"]["folder"]
    remove(folder / platform_name, folder / ".expo", WORK / "tmp")
    if platform_name == "android":
        for package in (folder / "node_modules").glob("**/android/build.gradle*"):
            remove(package.parent / "build", package.parent / ".cxx")


def compressed(paths):
    """The size of files when each is compressed with deflate, about what a store
    sends. With a header for each, as in a zip file."""
    return sum(len(zlib.compress(data, 9)) + 100 for data in paths)


def folder_size(folder):
    return sum(file.lstat().st_size for file in folder.rglob("*") if file.is_file() or file.is_symlink())


def summary(values):
    values = [value for value in values if value is not None]
    if not values:
        return None
    return {"median": statistics.median(values), "min": min(values), "max": max(values), "values": values}


def computer():
    def ask(*command):
        try:
            return subprocess.run(command, capture_output=True, text=True).stdout.strip()
        except OSError:
            return ""

    if platform.system() == "Darwin":
        name = f"{ask('sysctl', '-n', 'machdep.cpu.brand_string')}, {ask('sysctl', '-n', 'hw.ncpu')} cores"
        memory, system = int(ask("sysctl", "-n", "hw.memsize") or 0), f"macOS {ask('sw_vers', '-productVersion')}"
    else:
        name = f"{platform.processor() or platform.machine()}, {os.cpu_count()} cores"
        memory, system = os.sysconf("SC_PAGE_SIZE") * os.sysconf("SC_PHYS_PAGES"), platform.platform()
    return f"{name}, {round(memory / 2**30)} GB, {system}"


def power():
    """Where the computer gets its power from: a battery can make it slower."""
    if platform.system() != "Darwin":
        return "power source not known"
    source = subprocess.run(["pmset", "-g", "batt"], capture_output=True, text=True).stdout
    settings = subprocess.run(["pmset", "-g"], capture_output=True, text=True).stdout
    text = "on battery" if "Battery Power" in source else "on mains power"
    return f"{text}, in low power mode" if re.search(r"lowpowermode\s+1", settings) else text


def stay_awake():
    """Keeps a Mac from falling asleep for as long as this runs."""
    if platform.system() == "Darwin":
        subprocess.Popen(["caffeinate", "-i", "-s", "-w", str(os.getpid())])


def versions(apps):
    first = lambda *command: (run(command, check=False).strip().splitlines() or ["?"])[0]
    found = {"rust": first("rustc", "--version"), "commit": first("git", "log", "-1", "--format=%h", "--", ":/crates", ":/modules", ":/Cargo.toml")}
    found["uxide"] = re.search(r'^version = "(.+)"', (ROOT / "Cargo.toml").read_text(), re.M)[1]
    if "expo" in apps:
        packages = json.loads((APPS["expo"]["folder"] / "package.json").read_text())["dependencies"]
        found.update({name: packages[name] for name in ("expo", "react-native", "@shopify/flash-list")})
        found["node"] = first("node", "--version")
    return found


class Load:
    """How busy the computer was: numbers from a busy one say little."""

    def __init__(self):
        self.values = []

    def note(self):
        self.values.append(round(os.getloadavg()[0], 1))

    def text(self):
        cores = os.cpu_count()
        return f"load {min(self.values)} to {max(self.values)} on {cores} cores" if self.values else "load not known"


class Follow:
    """A command that keeps running, such as `uxide run --hot`, and its output."""

    def __init__(self, command, folder, env):
        self.lines = []
        self.process = subprocess.Popen(
            [str(part) for part in command],
            cwd=folder,
            env=env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            errors="replace",
            # A group of its own, so that `stop` also ends what it has started.
            start_new_session=True,
        )
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        for line in self.process.stdout:
            self.lines.append(line.rstrip())

    def wait_for(self, text, seconds, since=0):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            if any(re.search(text, line) for line in self.lines[since:]):
                return
            if self.process.poll() is not None:
                break
            time.sleep(0.05)
        last = "\n".join(self.lines[-40:])
        raise SystemExit(f"{last}\nerror: waited in vain for `{text}`")

    def stop(self):
        for sign in (signal.SIGTERM, signal.SIGKILL):
            try:
                os.killpg(self.process.pid, sign)
                self.process.wait(10)
            except subprocess.TimeoutExpired:
                continue
            except (ProcessLookupError, PermissionError):
                # macOS says so when only ended ones are left in the group.
                self.process.kill()
                break


def changes(app, count, pixel):
    """Saves the app with another color of the strip, and waits until `pixel`
    sees it. Returns the seconds. The file is as before afterwards."""
    path, line, other = STRIP_LINE[app]
    original = path.read_text()
    if original.count(line) != 1:
        sys.exit(f"error: {path} must have `{line}` once")
    seconds = []
    try:
        for number in range(count):
            color = COLORS[number % len(COLORS)]
            started = time.monotonic()
            path.write_text(original.replace(line, other.format(*color)))
            seconds.append(pixel(color, started))
            time.sleep(1.5)
    finally:
        path.write_text(original)
    return seconds


def near(one, two):
    # The color space of the screen moves colors a little.
    return all(abs(a - b) <= 24 for a, b in zip(one, two))


def zip_entries(path):
    with zipfile.ZipFile(path) as archive:
        return {info.filename: archive.read(info) for info in archive.infolist() if not info.is_dir()}
