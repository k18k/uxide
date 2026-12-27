"""Makes the pictures of both apps: the same files for each, from nothing.

40 pictures of 192 by 192 pixels, soft like a photo so that they do not
compress to nothing, and an icon. Always the same bytes.
"""

import math
import pathlib
import random
import struct
import zlib

HERE = pathlib.Path(__file__).parent
COUNT = 40
SIDE = 192


def png(width, height, rows):
    """An RGB picture from rows of bytes."""

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    head = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    # The filter "Sub" keeps the difference to the pixel on the left.
    lines = (b"\x01" + bytes((row[i] - (row[i - 3] if i > 2 else 0)) & 255 for i in range(len(row))) for row in rows)
    data = zlib.compress(b"".join(lines), 9)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", data) + chunk(b"IEND", b"")


def portrait(number):
    chance = random.Random(number)
    back = [chance.randrange(60, 220) for _ in range(3)]
    front = [chance.randrange(60, 220) for _ in range(3)]
    waves = [(chance.uniform(0.01, 0.05), chance.uniform(0.01, 0.05), chance.uniform(0, 6)) for _ in range(3)]
    rows = []
    for y in range(SIDE):
        row = bytearray()
        for x in range(SIDE):
            light = sum(math.sin(x * a + y * b + c) for a, b, c in waves) * 12
            head = (x - 96) ** 2 + (y - 74) ** 2 < 38**2 or (x - 96) ** 2 / 72**2 + (y - 190) ** 2 / 74**2 < 1
            grain = chance.randrange(-3, 4)
            row += bytes(max(0, min(255, int(part + light + grain))) for part in (front if head else back))
        rows.append(row)
    return png(SIDE, SIDE, rows)


def icon():
    side = 1024
    plain = bytearray((15, 118, 110) * side)
    bars = bytearray(plain)
    for left, right in ((232, 392), (432, 592), (632, 792)):
        bars[left * 3 : right * 3] = bytes((255, 255, 255)) * (right - left)
    return png(side, side, [bars if 262 <= y < 762 else plain for y in range(side)])


def make():
    folders = [HERE / "uxide/assets", HERE / "expo/assets"]
    wanted = {f"people/{number}.png": lambda number=number: portrait(number) for number in range(COUNT)}
    wanted["icon.png"] = icon
    for name, draw in wanted.items():
        missing = [folder / name for folder in folders if not (folder / name).is_file()]
        if missing:
            data = draw()
            for path in missing:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(data)


if __name__ == "__main__":
    make()
