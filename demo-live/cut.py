"""Makes the films of uxide.dev of what shots.sh has recorded: one for each step that shows something new, with its first
and its last picture."""

import hashlib
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
FILMS, SITE = HERE / "target/films", HERE.parent / "website"
SHOTS = SITE / "shots"
STEPS = ("03", "04", "08", "09", "10", "11", "12", "13", "14", "15", "16", "17", "18", "19", "20", "21", "25")
# These begin before the app is open: `uxide run` starts it.
OPENING = ("03", "08")
# After a change of native code the app starts again, as it did for step 21.
AGAIN = {"ios": "23", "android": "24"}
LONGEST = 5.5
# What moves by itself is to be seen at its own pace.
LONGER = {"21": 7.5}
# The steps that are named after the system: `cut.py both 18 21`.
ONLY = sys.argv[2:]
RATE, WIDE, HIGH = 10, 72, 160


def run(*command):
    return subprocess.run(command, check=True, capture_output=True).stdout


def small(film):
    """The frames of a film as a few grey dots each, to compare them."""
    dots = run("ffmpeg", "-v", "error", "-i", str(film), "-vf", f"fps={RATE},scale={WIDE}:{HIGH},format=gray", "-f", "rawvideo", "-")
    size = WIDE * HIGH
    return [dots[at : at + size] for at in range(0, len(dots) - size + 1, size)]


def difference(one, other):
    # Without the bar at the top.
    return sum(abs(a - b) for a, b in zip(one[WIDE * 12 :], other[WIDE * 12 :]))


def shifts(pictures, frames, start):
    """How much later than it says the film began, for each picture by its time. A recorder does not tell, and the one of
    the simulator loses seconds on the way. So: the shifts with which all pictures are in the film where they should be,
    with as few changes as possible."""
    lates = range(-15, 70)
    worst, change = 10**9, 150_000
    costs, ways = [0] * len(lates), []
    for at, dots in pictures:
        place = round((at - start) * RATE)
        unlike = {
            at: difference(frames[at], dots) for at in range(place - lates[-1] - 3, place - lates[0] + 4) if 0 <= at < len(frames)
        }
        # Also a little before and after, so that it is the middle of the time in which the phone stood still.
        here = [max(unlike.get(place - late + near, worst) for near in (-3, 0, 3)) for late in lates]
        cheapest = min(range(len(lates)), key=costs.__getitem__)
        ways.append([at if costs[at] <= costs[cheapest] + change else cheapest for at in range(len(lates))])
        costs = [min(cost, costs[cheapest] + change) + own for cost, own in zip(costs, here)]
    at, found = min(range(len(lates)), key=costs.__getitem__), {}
    for (time, _), way in zip(reversed(pictures), reversed(ways)):
        found[time] = lates[at] / RATE
        at = way[at]
    return found


def seconds(film):
    return float(run("ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(film)))


def cut(source, begin, end, longest, to):
    speed = max(1, (end - begin) / longest)
    change = f"fps=30,trim={begin:.3f}:{end:.3f},setpts=(PTS-STARTPTS)/{speed},scale=540:-2,format=yuv420p"
    run("ffmpeg", "-v", "error", "-y", "-i", str(source), "-an", "-vf", change, "-c:v", "libx264", "-preset", "veryslow",
        "-crf", "26", "-movflags", "+faststart", f"{to}.mp4")
    still = FILMS / f"{to.parent.name}-still.png"
    for name, at in (("first", ()), ("last", ("-sseof", "-0.1"))):
        run("ffmpeg", "-v", "error", "-y", *at, "-i", f"{to}.mp4", "-frames:v", "1", "-update", "1", str(still))
        run("cwebp", "-quiet", "-q", "84", str(still), "-o", f"{to}-{name}.webp")


for system in ("ios", "android") if sys.argv[1] == "both" else (sys.argv[1],):
    to, ending = SHOTS / system, "mov" if system == "ios" else "webm"
    to.mkdir(parents=True, exist_ok=True)
    taken = {}
    for picture in sorted((HERE / "target/uxide/todos-test/screenshots" / system).glob("[0-9][0-9]-[0-9].png")):
        taken.setdefault(picture.stem[:2], []).append((picture.stat().st_mtime, small(picture)[0]))
    parts = ONLY or sorted(film.stem.split("-s")[1] for film in FILMS.glob(f"{system}-s*.{ending}") if film.stem[-2:] not in STEPS or film.stem[-3:] == "s10")
    for part in parts:
        film = FILMS / f"{system}-s{part}.{ending}"
        frames, start = small(film), float((FILMS / f"{film.name}.start").read_text())
        # The pictures of step 5 are of a later run.
        steps = {
            step: [picture for picture in pictures if picture[0] > start]
            for step, pictures in taken.items()
            if max((name for name in parts if step.startswith(name)), key=len, default="") == part and step != "05"
        }

        late = shifts([picture for step in steps.values() for picture in step], frames, start)

        def opening(before):
            """When the app opened: the screen of an app is bright, the one with all apps is not."""
            at = round(before * RATE)
            # Step 21 is dark itself: its first picture is the bright one of the start.
            while at > 0 and sum(frames[at]) / len(frames[at]) <= 190:
                at -= 1
            while at > 0 and sum(frames[at]) / len(frames[at]) > 190:
                at -= 1
            return max(0, at / RATE - (0.5 if system == "ios" else 0))

        for step, pictures_of in steps.items():
            if step not in STEPS:
                continue
            (begin, _), (end, _) = pictures_of[0], pictures_of[-1]
            first, last = begin - start - late[begin] - 0.6, end - start - late[end] + 0.3
            print(f"{system} {step}: {first:.1f} to {last:.1f} s, {late[begin]:+.1f} {late[end]:+.1f}")
            cut(film, opening(first) if step in OPENING else first, last, LONGER.get(step, LONGEST), to / step)
            if step == "21":
                cut(film, opening(first), first, LONGEST, to / AGAIN[system])

    if ONLY:
        continue
    film = FILMS / f"{system}-05.{ending}"
    cut(film, 0, seconds(film), LONGEST, to / "05")
    # It lasts as long as the three commands take that are typed meanwhile.
    film = FILMS / f"{system}-boot.{ending}"
    cut(film, 0, seconds(film), 3.5, to / "01")

# A browser keeps them for a year, so their address changes with them.
mark = hashlib.sha256(b"".join(file.read_bytes() for file in sorted(SHOTS.glob("*/*.*")))).hexdigest()[:8]
page = SITE / "index.html"
page.write_text(re.sub(r'data-shots="[^"]*"', f'data-shots="{mark}"', page.read_text()))
