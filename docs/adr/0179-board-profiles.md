# 0179 · Preserve source controls and distinguish machining from markings

2026-12-25 · [M8O](../specs/013-m08o.md) · [Evidence](../verification/013-m08o.md)

KiCad can display a closed board even when adjacent endpoints differ by a few nanometres. Exact chaining rejected such boards. Widening coincidence for the entire engine would also change connectivity. Storing only straight approximations would discard the information needed for subsequent edits.

Keep the original coordinates, shape controls and relevant style with the contour spans. During import only, close unambiguous endpoint pairs up to 10 µm apart after exact matching. Record non-exact joins and avoid a duplicate interval on collinear overlap. Derive the same closed path for clearance, pours, display, assembly and manufacturing. Use sufficient plot resolution to keep distinct endpoints. Refuse a destructive precision change or ambiguous repair. Ordinary native edits retain shared vertices and do not acquire this tolerance.

Store dimensions and alignment marks as editable objects with independent witnesses, formatting and layer roles. A mark on the source outline layer can be printed separately without introducing a milling operation. A copper mark contributes real geometry to checks and publication. Where lettering changes, require explicit copper review before output. Preserve footprint placement relationships for source-owned measurements independently of board-level annotations.
