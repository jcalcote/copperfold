# 0015. Derive positive copper from the board

Accepted 2026-12-13. Extends [0002](0002-native-files.md) and [0004](0004-schematic-pcb-eco.md).

[Altium's signal layer polygons](https://www.altium.com/documentation/altium-designer/pcb/signal-layer-polygons), reviewed 2026-12-13, separate the editable perimeter, connection rules, pour order, shelving and repouring. Copperfold stores these inputs with the PCB. A polygon belongs to a physical PCB net. Its identity survives renames. Removing a net requires resolving its polygon references first.

Use the same engine result for desktop rendering, routed connectivity, checks and Gerber output. Boolean operations and offsets use i_overlay in native coordinate space. Triangulation serves display only. This keeps the CAM contours independent of tessellation and screen scale. A one-entry thread-local cache compares the PCB and footprint library including unsaved edits. A miss rebuilds the complete plan in descending priority. This bounds retained snapshots and avoids collisions across owner sessions, undo and previews. The tradeoff is synchronous latency during edits on dense boards.

The [polygon contract](../specs/polygon-pours.md) defines the supported subset. Scoped connection rules, incremental invalidation and additional fill modes can evolve independently of the native outline.
