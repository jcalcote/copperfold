# 0053 · Derive plane copper and commit individual vias

Accepted 2026-12-17. Extends [0015](0015-derived-polygon-copper.md) and [0052](0052-signal-timing.md).

Use ranked positive polygon pours to subdivide the internal plane assigned in the layer stack. The plane fills the remainder last. A subtraction can leave an interior ring owned by one polygon. A standalone cutout excludes all pours on the layer. Store the distinction and thermal overrides in required Board/Data field 15 so older readers stop before silently changing copper.

Use the same regenerated contours for inspection, return checks, via placement and fabrication. Island indices are meaningful only within one revision. Removing a simple isolated island creates an editable cutout. A small outward margin of two native units prevents rounding remnants. Reject a margin that intersects another retained island.

Preview and commit run the same engine actions. Each accepted via becomes an ordinary board via. Users can edit it independently or undo the transaction. Subsequent routing and net changes cannot automatically reposition the field. Recheck attachments after a repour. See [scope and public references](../specs/polygon-pours.md#plane-and-polygon-workflows).
