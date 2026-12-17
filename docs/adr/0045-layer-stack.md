# 0045 · Stable copper identities and physical drill spans

Accepted 2026-12-17. See [multilayer boards](../specs/layer-stack.md) and W08-24–26.

Copper objects must retain their identities through layer renames and reordering. A drill program must specify the physical foils it reaches. Store the order on the board and reference copper by stable slots. Keep native codes 1–5 intact. Codes 101–162 identify inner slots 1–62. The 64-bit contact mask reserves bits zero and one for the outside faces. A persisted via mask of 3 means through, expanded only against the current board. Other via masks must contain exactly a contiguous interval. Reject a stack change that would silently change a partial drill's endpoints or invalidate copper.

A board without an explicit stack retains its two-layer representation. Board/Data record 40 gains required field 10 for the ordered stack when present. Older readers must reject unfamiliar required data. Save the PCB and any changed output job together through the existing Save All operation. These documents still have separate histories. A single edit undoes both in memory.

Use the same positive copper geometry for internal planes, split areas, connectivity, checks, rendering and plots. This avoids a second polarity-dependent clearance implementation. The cost is that the current split workflow uses polygons. Use one via definition per physical span in this version. A change to that definition affects existing vias on the span. Multiple processes on one span and backdrilling need additional design work.
