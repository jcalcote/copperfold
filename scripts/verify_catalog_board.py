#!/usr/bin/env python3
"""Compare the Power IO catalog fixture with native geometry and independent package dimensions."""
import argparse
from collections import Counter, defaultdict
from pathlib import Path

from gerbonara import ExcellonFile
from power_io_cam import gerber_objects, item, micron, stroke, verify_geometry
from verify_outputs import native_reference


def verify(project, outputs, led_at=(17.78, 17.78)):
    verify_geometry(outputs, native_reference(project))
    # Top view, mm. J1/J2 = 2.54 mm vertical headers; cathode on the LED flat.
    through = Counter()
    holes = Counter()
    for x in (8, 38):
        through[item("rectangle", x, 20.32, 2.19, 1.587)] += 1
        through[item("obround", x, 17.78, 2.19, 1.587)] += 1
        for y in (20.32, 17.78):
            holes[item("hole", x, y, 1.0)] += 1
    led_x, led_y = led_at
    cathode, anode = led_x - 1.27, led_x + 1.27
    through[item("rectangle", cathode, led_y, 1.4, 1.4)] += 1
    through[item("circle", anode, led_y, 1.4)] += 1
    for x in (cathode, anode):
        holes[item("hole", x, led_y, 0.8)] += 1
    lands = through.copy()
    for x in (30.125, 31.875):
        lands[item("rectangle", x, 17.78, 0.95, 0.90)] += 1
    for side, expected in (("top", lands), ("bottom", through)):
        for layer in ("mask", "copper"):
            objects = gerber_objects(outputs / f"{side}_{layer}.gbr")
            assert Counter(o for o in objects if o[0] != "line") == expected, (side, layer)
    # Trace the parsed top copper from each LED pin to its intended far land.
    # R1's larger replacement land still contains the original route endpoint.
    graph = defaultdict(set)
    for obj in gerber_objects(outputs / "top_copper.gbr"):
        if obj[0] == "line":
            a, b = obj[1:3], obj[3:5]
            graph[a].add(b)
            graph[b].add(a)
    for pin, target, half_size in (
        (cathode, (8, 17.78), (1.095, 0.7935)),
        (anode, (30.125, 17.78), (0.475, 0.45)),
    ):
        seen = set()
        pending = [(micron(pin), micron(led_y))]
        while pending:
            point = pending.pop()
            if point not in seen:
                seen.add(point)
                pending.extend(graph[point] - seen)
        assert any(abs(x - micron(target[0])) <= micron(half_size[0])
                   and abs(y - micron(target[1])) <= micron(half_size[1])
                   for x, y in seen), f"LED at {pin},{led_y} has no trace to {target}"
    drill = ExcellonFile.open(outputs / "plated.drl")
    assert Counter(item("hole", h.x, h.y, h.tool.diameter) for h in drill.objects) == holes
    silk = set(gerber_objects(outputs / "top_silkscreen.gbr"))
    # Source vertical LED has two short flat strokes on the cathode side.
    for sign in (-1, 1):
        x = cathode - 0.33
        assert stroke((x, led_y + sign*1.20), (x, led_y + sign*0.96), 0.2) in silk
    print("Both copper and mask films matched package pad positions, shapes and sizes. "
          "Six plated drill hits and the LED cathode legend matched.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path)
    parser.add_argument("outputs", type=Path)
    parser.add_argument("--led-at", type=float, nargs=2, metavar=("X_MM", "Y_MM"),
                        default=(17.78, 17.78), help="expected center of the vertical LED after placement")
    args = parser.parse_args()
    verify(args.project.resolve(), args.outputs.resolve(), args.led_at)
