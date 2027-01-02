"""Films step 21 while its look is written: starts the app with `uxide run --hot`, saves one line after the other, those
that the page marks, and takes a picture after each reload. shots.sh calls it: hot.py ios|android <uxide> <device>"""

import html
import json
import os
import re
import signal
import subprocess
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
SITE, FILMS = HERE.parent / "website", HERE / "target/films"
STEP = HERE / "src/steps/s21.rs"
system, uxide, device = sys.argv[1:]
# As long as tour.js gives each line.
SECONDS = 0.6

page = (SITE / "index.html").read_text()
step = re.search(r'data-hot="21-hot".*?<pre class="code">(.*?)</pre>', page, re.S)[1]
marks = [html.unescape(mark).split("\n") for mark in re.findall(r"<mark>(.*?)</mark>", step, re.S)]
marks = [[line.strip() for line in mark if line.strip()] for mark in marks]
whole = STEP.read_text()
lines, stage_of, at = whole.split("\n"), {}, 0
for stage, mark in enumerate(marks, 1):
    for line in mark:
        # They are in the file in the same order.
        at = next(i for i in range(at, len(lines)) if lines[i].strip() == line)
        stage_of[at] = stage
        at += 1


def save(stage):
    STEP.write_text("\n".join(line for i, line in enumerate(lines) if stage_of.get(i, 0) <= stage))


def picture(stage):
    to = FILMS / f"{system}-hot-{stage:02}.png"
    if system == "ios":
        subprocess.run(["xcrun", "simctl", "io", device, "screenshot", str(to)], check=True, capture_output=True)
    else:
        to.write_bytes(subprocess.run(["adb", "-s", device, "exec-out", "screencap", "-p"], check=True, capture_output=True).stdout)
    return to


log = FILMS / f"{system}-hot.txt"


def until(text, times, seconds):
    end = time.time() + seconds
    while log.read_text().count(text) < times:
        if time.time() > end or running.poll() is not None:
            sys.exit(f"error: no `{text}` ({times}):\n{log.read_text()[-2000:]}")
        time.sleep(0.05)


# Whatever ends this, the file is whole again.
signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
save(0)
try:
    with log.open("w") as out:
        running = subprocess.Popen(
            [uxide, "run", system, "--hot", "--device", device, "--env", "STEP=21"],
            cwd=HERE, stdout=out, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, start_new_session=True,
        )
    try:
        # The server has two todos; the third is the one that the user has added in step 9.
        for _ in range(3000):
            try:
                ask = urllib.request.Request("http://127.0.0.1:8080/rpc/todos.add", json.dumps({"new": {"title": "Ship 0.11"}}).encode(), {"Content-Type": "application/json"})
                urllib.request.urlopen(ask, timeout=2).read()
                break
            except urllib.error.HTTPError as problem:
                sys.exit(f"error: the server does not take the todo: {problem.read()}")
            except OSError:
                if running.poll() is not None:
                    sys.exit(log.read_text()[-2000:])
                time.sleep(0.1)
        until("Hot reload is on", 1, 400)
        time.sleep(6)
        pictures = [picture(0)]
        for stage in range(1, len(marks) + 1):
            save(stage)
            until("Reloaded", stage, 60)
            time.sleep(1)
            pictures.append(picture(stage))
    finally:
        os.killpg(running.pid, signal.SIGINT)
        running.wait(20)
finally:
    STEP.write_text(whole)

print(system, *re.findall(r"Reloaded \((.*?)\)", log.read_text()))
to = SITE / "shots" / system / "21-hot"
run = lambda *command: subprocess.run(command, check=True, capture_output=True)
run("ffmpeg", "-v", "error", "-y", "-framerate", str(1 / SECONDS), "-i", str(FILMS / f"{system}-hot-%02d.png"), "-frames:v", str(round(len(pictures) * SECONDS * 30)),
    "-vf", "scale=540:-2,fps=30,format=yuv420p", "-c:v", "libx264", "-preset", "veryslow", "-crf", "24", "-movflags", "+faststart", f"{to}.mp4")
for name, source in (("first", pictures[0]), ("last", pictures[-1])):
    run("cwebp", "-quiet", "-q", "84", "-resize", "540", "0", str(source), "-o", f"{to}-{name}.webp")
