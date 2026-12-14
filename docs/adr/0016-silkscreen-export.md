# 0016. Clip silkscreen in the Gerber exporter

Accepted 2026-12-13. See [fabrication outputs](../specs/outputs.md#silkscreen-at-the-board-edge).

An edge-mounted component can legitimately extend beyond a PCB. Keep its complete library outline, placement and editor rendering. Intersect positive overlay ink on either face with the plotted perimeter after placement transforms and before Gerber serialization. Other layers retain their existing processing.

[Altium's preparation command](https://www.altium.com/documentation/altium-designer/preparing-silkscreen-pcb), reviewed 2026-12-13, can change board objects. Copperfold performs this narrower operation automatically at export to keep overhanging footprints reusable. A designer who needs a legible edge label should move it on the PCB. The output job leaves design history untouched.
