# 0176 · Keep a custom pad and its mask artwork distinct

2026-12-25 · [Contract](../specs/013-m08n3.md) · [Checks](../verification/013-m08n3.md)

A solder jumper can expose two pads through one mask opening. The jumper remains electrically open until a conductive bridge is added. [Altium custom copper](https://www.altium.com/documentation/altium-designer/pcb/custom-pad-stack) and the [KiCad pad definition](https://dev-docs.kicad.org/en/file-formats/sexpr-intro/index.html#_footprint) allow a pad to have more than the geometry of its anchor.

- Keep one electrical identity per physical land. Its metal includes the anchor and attached polygon primitives. Preserve the recesses, edge strokes and any anchor material beyond those outlines. A zone clearance envelope cannot determine copper contact.
- Calculate pad openings from the effective land. Retain the independent mask rectangle on the footprint, including when it overlaps both pads. Moving the footprint carries the rectangle. Editing one pad leaves it in place.
- Check solder exposure separately from electrical clearance. Allowing mask bridges within a footprint never authorizes a copper short or exposure of an unrelated track.
- Import the project's curve accuracy with affected lands. Use 0.005 mm for absent project settings. Compare composed Gerber areas and separations against independent plots after retiring the source. Compare copper separately from mask and paste.
