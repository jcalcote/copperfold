# 0028 · Preserve physical connectivity across a schematic selection

Accepted 2026-12-15

A named net can contain physically separate branches. Comparing compiled net names alone would let a drag cut one branch without reporting a change. A shared junction also cannot follow two groups moving in opposite directions.

The shared engine moves the selected geometry rigidly, adapts external wire ends and generates short connections to fixed contacts. A vertex-free crossing has no connection. The engine compares the membership of every physical island before and after, excluding only newly generated bridge IDs. A flag contributes to the signature of the islands it touches after compilation. This keeps its ERC role without introducing junctions.

The desktop previews on a disposable sheet. Rejected proposals can be displayed for correction. Transactions rerun validation against the authoritative project. One accepted drop is one undo step. An exact inverse translation of the same set at the adjacent history tip restores authored geometry from that snapshot, including the IDs and bends of pre-existing wires. This avoids persisting routing history in the file format. A subsequent edit or reopen ends that guarantee.

This is a bounded local routing search. If a valid route is missed the user may need to move a smaller group or change the drop location. See [interaction contract](../specs/connected-drag.md).
