# 0013. Give a physical package an identity independent of its drawn gates

Accepted 2026-12-06.

The 74HC02 has four logic gates. A designer can place two gates on the main schematic and the power pins on another sheet before deciding where to use the other gates. Deleting the first gate must keep the placed footprint and its copper.

Each placed part has an occurrence UUID and refers to a unit definition. The first placement allocates a package UUID. Siblings share that UUID, the base reference, value and selected footprint. A transaction changing shared properties updates the siblings together. The save group covers participating sheet files when package membership or shared properties change. A single-unit component uses its occurrence UUID as its physical identity, preserving existing PCB links.

Each library unit carries the family UUID, unit number and display mode. A physical pin is identified within the package by its pad mapping. Multiple drawings of a common pin share electrical connectivity. A whole-chip representation occupies the gates whose dedicated pads it includes. The engine checks occupancy with the project revision when it commits a placement or reassignment.

ECO, fitted-state overrides, BOM and placement output refer to the physical device. A sheet position, transform, wire contact, selection or undo target can still identify a particular occurrence. [Placement contract and Altium references](../specs/multi-part-components.md) · [Native document ownership](0012-hierarchical-schematic-documents.md)

A board-initiated gate swap exchanges pad and routed-island net assignments on the PCB first. The board stores the pending pair of schematic identities until Design → Update Schematics changes their sub-part IDs. Scope is two compatible unlocked gates in one physical package. [Altium back-annotation](https://www.altium.com/documentation/altium-designer/sch-pcb/swapping-pins-pairs-parts)
