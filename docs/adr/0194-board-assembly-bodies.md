# 0194. Own independent enclosure occurrences in the PCB

2026-12-27 · [M11 geometry and interaction contract](../specs/015-m11.md)

A case surrounds a board. Attaching its STEP model to a footprint repeats it at every matching component. Represent it as a free board object with its own stable identity, transform, display and source. Keep it out of schematic synchronization, component counts and electrical fabrication.

Capture accepted model data with the PCB, including linked models. An external reference is an optional local refresh source. Store the trusted location separately on that workstation. A reviewer opening a copied project can inspect, measure and export the accepted assembly offline. Replacing the source requires a deliberate edit. Each occurrence has an independent lifetime.

Preserve legacy screening for pairs with no matching scoped rule. Make actual-solid testing explicit. Compare XY and Z using the same pair of points. Combining two unrelated closest pairs can report a collision inside a correctly fitting recess. Expose unsupported geometry and effort limits in results, since a bounding box or positive surface gap alone cannot prove clearance.
