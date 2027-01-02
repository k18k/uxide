"""Makes what uxide.dev shows of what shots.sh has recorded: all pictures, and short films of what moves."""

import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
FILMS, SITE = HERE / "target/films", HERE.parent / "website/shots"
# The steps in which the system shows something that moves. For the others a picture says the same.
MOVING = ("11", "12", "13", "14", "15", "16", "17")
RATE, WIDE, HIGH = 10, 36, 80


def run(*command, **more):
    return subprocess.run(command, check=True, capture_output=True, **more).stdout


def small(film, *more):
    """The frames of a film as a few grey dots each, to compare them."""
    dots = run("ffmpeg", "-v", "error", "-i", str(film), "-vf", f"fps={RATE},scale={WIDE}:{HIGH},format=gray", *more, "-f", "rawvideo", "-")
    size = WIDE * HIGH
    return [dots[at : at + size] for at in range(0, len(dots) - size + 1, size)]


def difference(one, other):
    # Without the bar at the top.
    return sum(abs(a - b) for a, b in zip(one[WIDE * 6 :: 3], other[WIDE * 6 :: 3]))


def webp(picture, to):
    run("cwebp", "-quiet", "-q", "82", "-resize", "360", "0", str(picture), "-o", str(to))


def encode(source, begin, length, speed, to):
    change = f"fps=30,trim={begin:.3f}:{begin + length:.3f},setpts=(PTS-STARTPTS)/{speed},scale=360:-2,format=yuv420p"
    run("ffmpeg", "-v", "error", "-y", "-i", str(source), "-an", "-vf", change, "-c:v", "libx264", "-preset", "veryslow",
        "-crf", "27", "-movflags", "+faststart", str(to))


def seconds(film):
    return float(run("ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(film)))


for system in ("ios", "android") if sys.argv[1] == "both" else (sys.argv[1],):
    to, end = SITE / system, "mov" if system == "ios" else "webm"
    to.mkdir(parents=True, exist_ok=True)
    pictures = sorted((HERE / "target/uxide/todos-test/screenshots" / system).glob("*.png"))
    for picture in pictures:
        webp(picture, to / f"{picture.stem}.webp")

    # A recorder does not say when its first frame was. The pictures do: each has to be in the film at its time.
    whole = FILMS / f"{system}.{end}"
    frames = small(whole)
    start = float((FILMS / f"{whole.name}.start").read_text())
    taken = [(picture.stat().st_mtime - start, small(picture)[0]) for picture in pictures]

    def unlike(late):
        found = [(round((at - late / RATE) * RATE), dots) for at, dots in taken]
        found = [difference(frames[at], dots) for at, dots in found if 0 <= at < len(frames)]
        return sum(found) / len(found) if len(found) > len(taken) * 0.8 else float("inf")

    late = min(range(-30, 80), key=unlike) / RATE
    print(f"{system}: the film began {late:.1f} s late")
    for step in MOVING:
        times = [picture.stat().st_mtime - start - late for picture in pictures if picture.stem.startswith(f"{step}-")]
        begin = max(0, min(times) + 0.2)
        encode(whole, begin, max(times) - begin, 1, to / f"{step}.mp4")

    boot = FILMS / f"{system}-boot.{end}"
    encode(boot, 0, seconds(boot), max(1, seconds(boot) / 7), to / "01.mp4")
    for name, at in (("01-1", ()), ("01-2", ("-sseof", "-0.2"))):
        run("ffmpeg", "-v", "error", "-y", *at, "-i", str(boot), "-frames:v", "1", "-update", "1", str(FILMS / "still.png"))
        webp(FILMS / "still.png", to / f"{name}.webp")

# How long the longer of both films takes, for the bar that fills meanwhile.
page = SITE.parent / "index.html"


def length(found):
    films = [SITE / system / f"{found[1]}.mp4" for system in ("ios", "android")]
    return f'data-film="{found[1]}" data-seconds="{max(seconds(film) for film in films if film.is_file()):.1f}"'


page.write_text(re.sub(r'data-film="(\d\d)" data-seconds="[^"]*"', length, page.read_text()))
