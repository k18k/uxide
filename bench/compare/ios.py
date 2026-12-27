"""The measurements on an iPhone or in a simulator, with the tools of Xcode."""

import json
import re
import subprocess
import sys
import time

from common import (
    APPS, HERE, PORT, STRIP, WORK, Follow, changes, compressed, environment, folder_size, forget_expo_builds, near, remove,
    run, say, summary, timed,
)


class Phone:
    def __init__(self, wanted, team):
        self.team = team
        listed = json.loads(run(["xcrun", "simctl", "list", "devices", "available", "--json"]))["devices"]
        simulators = [dict(device, system=system) for system, devices in listed.items() for device in devices if "iOS" in system]
        file = WORK / "devices.json"
        WORK.mkdir(exist_ok=True)
        run(["xcrun", "devicectl", "list", "devices", "--json-output", file], check=False)
        phones = json.loads(file.read_text())["result"]["devices"] if file.is_file() else []
        # Newer versions of Xcode list simulators here too.
        kinds = [phone.get("hardwareProperties", {}) for phone in phones]
        phones = [phone for phone, kind in zip(phones, kinds) if kind.get("platform") == "iOS" and kind.get("reality") != "simulated"]

        def is_wanted(*names):
            return wanted in names if wanted else True

        found = [phone for phone in phones if is_wanted(phone["identifier"], phone["deviceProperties"]["name"], phone["hardwareProperties"].get("udid"))]
        self.is_simulator = not found
        if found:
            hardware, system = found[0]["hardwareProperties"], found[0]["deviceProperties"]
            self.id, self.device = hardware["udid"], found[0]["identifier"]
            self.text = f"{hardware['marketingName']}, iOS {system['osVersionNumber']}"
            if not team:
                sys.exit("error: a phone takes only signed apps: name your team with --team ABCDE12345")
            return
        running = [device for device in simulators if device["state"] == "Booted" and is_wanted(device["name"], device["udid"])]
        if len(running) != 1:
            names = ", ".join(device["name"] for device in running)
            sys.exit(f"error: no iPhone found, and {'several simulators run: ' + names if running else 'no such simulator is running'}. Name one with --device.")
        self.id = self.device = running[0]["udid"]
        kind = running[0]["deviceTypeIdentifier"].rsplit(".", 1)[-1].replace("-", " ")
        version = re.search(r"iOS-(\d+)-(\d+)", running[0]["system"])
        self.text = f"simulator of {kind}, iOS {version[1]}.{version[2]}"

    @property
    def destination(self):
        return f"platform=iOS{' Simulator' if self.is_simulator else ''},id={self.id}"

    def install(self, path):
        if self.is_simulator:
            run(["xcrun", "simctl", "install", self.id, path])
        else:
            run(["xcrun", "devicectl", "device", "install", "app", "--device", self.device, path])

    def uninstall(self, app):
        if self.is_simulator:
            run(["xcrun", "simctl", "uninstall", self.id, APPS[app]["id"]], check=False)
        else:
            run(["xcrun", "devicectl", "device", "uninstall", "app", "--device", self.device, APPS[app]["id"]], check=False)


# ---------------------------------------------------------------------------
# Builds and sizes
# ---------------------------------------------------------------------------


def project(app):
    if app == "uxide":
        return ["-project", HERE / "uxide/target/uxide/compare/ios/App.xcodeproj", "-scheme", "App"]
    return ["-workspace", HERE / "expo/ios/CompareE.xcworkspace", "-scheme", "CompareE"]


def xcodebuild(app, destination, action, *more, configuration="Release"):
    return ["xcodebuild", *project(app), "-configuration", configuration, "-destination", destination,
            "-derivedDataPath", WORK / f"ios-{app}", "-quiet", *more, action]


def build(app, command, is_clean):
    """A release build for a phone, not signed, as each documentation describes
    it. Returns the seconds."""
    folder, unsigned = APPS[app]["folder"], "CODE_SIGNING_ALLOWED=NO"
    if is_clean:
        remove(WORK / f"ios-{app}")
    if app == "uxide":
        if is_clean:
            remove(folder / "target")
        return timed([command, "build", "ios"], folder)
    if is_clean:
        forget_expo_builds("ios")
    seconds = timed(["npx", "--yes", "expo", "prebuild", "--platform", "ios"], folder)
    return round(seconds + timed(xcodebuild(app, "generic/platform=iOS", "build", unsigned), folder), 1)


def archive(phone, app):
    """What would go to the App Store. Xcode takes out symbols only here."""
    path = WORK / f"{app}.xcarchive"
    remove(path)
    signing = ["CODE_SIGNING_ALLOWED=NO"]
    if phone and not phone.is_simulator:
        signing = ["-allowProvisioningUpdates", f"DEVELOPMENT_TEAM={phone.team}", "CODE_SIGN_STYLE=Automatic"]
    run(xcodebuild(app, "generic/platform=iOS", "archive", "-archivePath", path, *signing))
    return next((path / "Products/Applications").glob("*.app"))


def sizes(path):
    """Of one phone: the pictures of other screens are left out, as the App Store does."""
    files = {}
    for file in sorted(path.rglob("*")):
        if file.is_file() and not file.is_symlink():
            files[str(file.relative_to(path))] = file.read_bytes()
    for name in [name for name in files if name.endswith("Assets.car")]:
        thin = WORK / "thin.car"
        remove(thin)
        run(["xcrun", "--sdk", "iphoneos", "assetutil", "--idiom", "phone", "--scale", "3", "-o", thin, path / name], check=False)
        if thin.is_file():
            files[name] = thin.read_bytes()
    code = sum(len(data) for name, data in files.items() if data[:4] == b"\xcf\xfa\xed\xfe")
    return {"installed": sum(map(len, files.values())), "download": compressed(files.values()), "native_libraries": code}


def for_simulator(phone, app, configuration="Release"):
    run(xcodebuild(app, phone.destination, "build", configuration=configuration))
    products = WORK / f"ios-{app}/Build/Products/{configuration}-iphonesimulator"
    return next(products.glob("*.app"))


# ---------------------------------------------------------------------------
# On the phone
# ---------------------------------------------------------------------------


def test_command(phone, name):
    base = ["xcodebuild", "-project", HERE / "touch/Touch.xcodeproj", "-scheme", "Touch", "-destination", phone.destination,
            "-derivedDataPath", WORK / "touch"]
    if not phone.is_simulator:
        base += ["-allowProvisioningUpdates", f"DEVELOPMENT_TEAM={phone.team}"]
    results = WORK / f"{name}.xcresult"
    remove(results)
    return [*base, "-resultBundlePath", results, f"-only-testing:Touch/Touch/{name}", "test"]


def test(phone, name, apps, **values):
    """Runs one test of touch/. Returns its lines and its metrics."""
    names = ",".join(f"{APPS[app]['id']}={APPS[app]['label']}" for app in apps)
    # Xcode passes variables with this prefix on.
    env = environment(TEST_RUNNER_APPS=names, **{f"TEST_RUNNER_{key.upper()}": value for key, value in values.items()})
    said = run(test_command(phone, name), env=env)
    lines = [json.loads(line) for line in re.findall(r"COMPARE (\{.*\})", said)]
    metrics = run(["xcrun", "xcresulttool", "get", "test-results", "metrics", "--path", WORK / f"{name}.xcresult"], check=False)
    found = {}
    try:
        for part in json.loads(metrics):
            for one in part["testRuns"]:
                for metric in one["metrics"]:
                    found[metric["displayName"]] = {"unit": metric["unitOfMeasurement"], "values": metric["measurements"]}
    except (ValueError, KeyError, TypeError):
        pass
    return lines, found


def change(phone, app, command, count):
    """In a simulator only: Uxide cannot load a change on an iPhone."""
    folder, found = APPS[app]["folder"], {}
    phone.uninstall(app)

    def follow_changes(name):
        screen = Screen(phone)
        try:
            screen.wait(STRIP)
            time.sleep(4)
            found[name] = changes(app, count, screen.wait)
        finally:
            found[f"{name}_precision"] = screen.stop()

    if app == "uxide":
        for name, option in (("hot", "--hot"), ("watch", "--watch")):
            follow = Follow([command, "run", "ios", option, "--device", phone.id], folder, environment())
            try:
                follow.wait_for(r"^Hot reload is on|^Watching for changes", 900)
                follow_changes(name)
            finally:
                follow.stop()
        return found
    phone.install(for_simulator(phone, app, "Debug"))
    # With CI set, Metro does not look for changes.
    env = environment()
    env.pop("CI")
    env["EXPO_OFFLINE"] = "1"
    metro = Follow(["npx", "--yes", "expo", "start", "--localhost", "--port", PORT], folder, env)
    try:
        metro.wait_for(r"Waiting on|Metro waiting", 120)
        run(["xcrun", "simctl", "launch", phone.id, APPS[app]["id"], "-RCT_jsLocation", f"localhost:{PORT}"])
        follow_changes("hot")
    finally:
        metro.stop()
    return found


class Screen:
    """Looks at the strip above the list all the time, from inside the simulator:
    a picture taken with `simctl` takes a third of a second."""

    def __init__(self, phone):
        self.folder = WORK / "watch"
        remove(self.folder)
        self.folder.mkdir(parents=True)
        self.runner = Follow(test_command(phone, "testWatch"), HERE, environment(TEST_RUNNER_FOLDER=self.folder))

    def seen(self):
        """The colors with the moment each was first there. A simulator has the
        clock of the computer."""
        file = self.folder / "colors"
        lines = file.read_text().split("\n")[:-1] if file.is_file() else []
        return [(float(moment), tuple(map(int, color))) for moment, *color in map(str.split, lines)]

    def wait(self, color, started=0, seconds=180):
        # `started` is on the clock that only moves forward.
        offset = time.time() - time.monotonic()
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            for moment, one in self.seen():
                if moment / 1000 > started + offset and near(one, color):
                    return round(moment / 1000 - offset - started, 2)
            if self.runner.process.poll() is not None:
                sys.exit("\n".join(self.runner.lines[-20:]) + "\nerror: the test that watches the screen has ended")
            time.sleep(0.05)
        sys.exit(f"error: the color was not seen for {seconds} seconds")

    def stop(self):
        """Returns how often it has looked, in seconds."""
        (self.folder / "stop").touch()
        try:
            self.runner.process.wait(60)
        except subprocess.TimeoutExpired:
            self.runner.stop()
        file = self.folder / "pause"
        return round(float(file.read_text()) / 1000, 3) if file.is_file() else None


def measure(options, command, load, results):
    phone = Phone(options.device, options.team)
    results["device"], results["is_real"] = phone.text, not phone.is_simulator
    apps, wanted = options.apps, options.only
    say(f"Measuring on {results['device']}")
    if phone.is_simulator and "scroll" in wanted and len(wanted) > 1:
        say("Scrolling is left out: a simulator does not report lost frames. `--only scroll` runs it all the same.")
    if not phone.is_simulator and "change" in wanted:
        say("Changes are left out: Uxide cannot load one on an iPhone, so there is nothing to compare.")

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
        if {"size", "start", "memory", "scroll"} & set(wanted):
            say(f"{APPS[app]['name']}: archive")
            path = archive(phone, app)
            entry["size"] = sizes(path)
            if {"start", "memory", "scroll"} & set(wanted):
                phone.uninstall(app)
                phone.install(for_simulator(phone, app) if phone.is_simulator else path)
    if "start" in wanted:
        load.note()
        say(f"{options.starts} cold starts of each")
        lines, _ = test(phone, "testStarts", apps, starts=options.starts + 1)
        load.note()
        for app in apps:
            # The first one of each reads everything from the disk and is left out.
            own = [line for line in lines if line["app"] == APPS[app]["id"] and line["number"] > 0]
            results["apps"][app]["start"] = summary([round(line["tap"]) for line in own])
            results["apps"][app]["start_of_process"] = summary([round(line["process"]) for line in own if "process" in line])
    for app in apps:
        if "memory" in wanted:
            values = []
            for _ in range(options.rounds):
                load.note()
                say(f"{APPS[app]['name']}: a minute of rest, then the memory")
                values.append(test(phone, "testMemory", [app])[1])
            results["apps"][app]["memory_metrics"] = values
        # A simulator tells how long it scrolled, and nothing about lost frames.
        if "scroll" in wanted and (not phone.is_simulator or wanted == ["scroll"]):
            load.note()
            say(f"{APPS[app]['name']}: scrolling")
            lines, metrics = test(phone, "testScroll", [app], rounds=options.rounds)
            results["apps"][app]["scroll"] = {"flings": lines[0]["flings"], "metrics": metrics}
        if "change" in wanted and phone.is_simulator:
            load.note()
            say(f"{APPS[app]['name']}: from saving to seeing")
            results["apps"][app]["change"] = change(phone, app, command, options.changes)
        if not options.keep:
            phone.uninstall(app)
