"""Compares the pictures of the screens compiled in with those from a package.

compare.py <folder with the pictures>: needs a Mac, for `sips`.
"""
import pathlib, struct, subprocess, sys, tempfile

def pixels(picture, folder):
    bitmap = folder / (picture.stem + ".bmp")
    subprocess.run(["sips", "-s", "format", "bmp", str(picture), "--out", str(bitmap)], check=True, capture_output=True)
    data = bitmap.read_bytes()
    start, = struct.unpack_from("<I", data, 10)
    width, height = struct.unpack_from("<ii", data, 18)
    size = struct.unpack_from("<H", data, 28)[0] // 8
    row = (width * size + 3) // 4 * 4
    rows = [data[start + row * at:start + row * at + width * size] for at in range(abs(height))]
    return rows if height < 0 else rows[::-1], size

pictures = pathlib.Path(sys.argv[1])
different = 0
with tempfile.TemporaryDirectory() as folder:
    for package in sorted(pictures.glob("package-*.png")):
        compiled = pictures / package.name.replace("package-", "compiled-", 1)
        (a, size), (b, _) = pixels(package, pathlib.Path(folder)), pixels(compiled, pathlib.Path(folder))
        # The clock is in the top of both.
        top = len(a) * 6 // 100
        rows = [at for at in range(top, min(len(a), len(b))) if a[at] != b[at]]
        name = package.name.removeprefix("package-")
        if len(a) == len(b) and not rows:
            print(f"same       {name}")
            continue
        different += 1
        columns = [x // size for at in rows for x in range(len(a[at])) if a[at][x] != b[at][x]] or [0]
        most = max(abs(p - q) for at in rows for p, q in zip(a[at], b[at])) if rows else 0
        print(f"DIFFERENT  {name}: rows {rows[0] if rows else '-'} to {rows[-1] if rows else '-'}, "
              f"columns {min(columns)} to {max(columns)}, {len(set(columns))} wide, at most {most} of 255")
sys.exit(1 if different else 0)
