# 0048 · Preserve KiCad routing intent when importing a PCB

Accepted 2026-12-17. Extends [0047](0047-routing-policy.md). See [KiCad project import](../specs/kicad-project-import.md#physical-pcb-import--2026-12-17).

KiCad classes specify preferred routing sizes. Turning those into minimum or maximum limits would change which existing tracks pass DRC. Allow each cell in a routing triple to inherit independently. Resolve the first populated cell in priority order and retain its source for inspection and diagnostic navigation. Existing complete triples preserve their meaning.

Resolve source class assignments to stable PCB net IDs once. Keep source board minima, named classes and supported custom constraints separate. Import an explicit fabrication profile only when all four profile minima are available. Never infer a manufacturing process from the geometry of a via. Report unsupported conditions instead of making them apply to every net.

Store three-point routed arcs as editable centre arcs linked to the original net. The PCB engine already uses these for copper, connectivity and output. They retain the original endpoints within projection rounding but do not yet participate in every track-edit gesture. Rebuild hatch copper from the source pattern and split layer sets into individually editable objects. Grid phase, clipping and thermal rendering can differ. Verify native results and independently inspect fabrication output.

Each PCB phase now includes KiCad compatibility review and evidence in the workflow matrix. Public Altium documentation guides the import experience. KiCad documentation and project-owned fixtures define source semantics.
