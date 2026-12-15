# 0029. Separate user colors, drawing styles and net overrides

Accepted 2026-12-15

Existing imports can contain the same closed outline for an intentionally hollow
symbol and one that lost its background fill. Coloring every closed shape would
obscure internal details. A sheet can also appear in several physical channels.

Store default colors in desktop preferences. Persist explicit styles on the
corresponding library primitive or schematic object. Recover old backgrounds
only on request from matching source and geometry. Missing optional fields
preserve old drawings. No schema bump is needed.

Use physical wire IDs on the root sheet for compiled net overrides. A name
change preserves the highlight and repeated instances can differ. On a merge
the lowest colored wire ID wins deterministically. After a split each fragment
uses its surviving anchors. A net without a wire has no anchor. Transfer color
to PCB nets through a reviewable ECO without changing electrical identity.
Visibility stays local to each editor. See [behavior and sources](../specs/schematic-colors.md).
