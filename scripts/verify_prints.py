#!/usr/bin/env python3
"""Independent PDF checks using Poppler and Pillow after a debug build."""
import json
import pathlib
import shutil
import subprocess
import tempfile

from PIL import Image, ImageChops, ImageOps, ImageStat

ROOT = pathlib.Path(__file__).resolve().parents[1]
BIN = ROOT / "target/debug/copperfold"


def run(*args):
    return subprocess.check_output(args, cwd=ROOT)


def main():
    with tempfile.TemporaryDirectory() as d:
        tmp = pathlib.Path(d)
        demo = tmp / "channel"
        run("cargo", "run", "--locked", "--quiet", "-p", "eda-engine",
            "--example", "controller", "--", demo)
        doc = tmp / "schematic.pdf"
        result = run(BIN, "cli", demo / "controller.edaproj", "pdf", "schematics", doc)
        assert json.loads(result)["pages"] == 4
        raw = doc.read_bytes()
        assert b"/Outlines" in raw and raw.count(b"/GoTo") >= 3
        assert b"Ubuntu" in run("pdffonts", doc)
        assert b"Bank" in run("pdftotext", doc, "-")
        info = run("pdfinfo", doc).decode()
        size = next(row for row in info.splitlines() if row.startswith("Page size:"))
        w, _, h, *_ = size.split(":")[1].split()
        assert abs(float(w) * 25.4 / 72 - 200) < .01
        assert abs(float(h) * 25.4 / 72 - 160) < .01
        board = tmp / "power"
        shutil.copytree(ROOT / "fixtures/power_io_routed", board)
        images = []
        for mirror in (False, True):
            base = tmp / str(mirror)
            pdf = base.with_suffix(".pdf")
            profile = {"paper": [100, 80], "scale": 1, "mirror": mirror}
            run(BIN, "cli", board / "power_io.edaproj", "pdf", "pcb", pdf, json.dumps(profile))
            run("pdftoppm", "-r", "254", "-singlefile", "-png", pdf, base)
            mask = ImageOps.invert(Image.open(base.with_suffix(".png")).convert("L"))
            x, y, right, bottom = mask.getbbox()
            assert abs(right - x - 500) <= 4 and abs(bottom - y - 300) <= 4
            images.append(mask.crop((x, y, right, bottom)))
        a, b = images
        direct = ImageStat.Stat(ImageChops.difference(a, b)).mean[0]
        reflected = ImageStat.Stat(ImageChops.difference(a, ImageOps.mirror(b))).mean[0]
        assert direct > 1 and reflected < direct * .4, (direct, reflected)
        print("Channel Demo 4 pages, 200 × 160 mm root, text and links. Power IO 50 × 30 mm mirrored.")


if __name__ == "__main__":
    main()
