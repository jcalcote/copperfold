# 0174 · Distinguish a requested footprint from the board instance

2026-12-25 · [Contract](../specs/013-m08n.md) · [Controls](../verification/013-m08n.md)

[Altium’s Footprint Manager](https://www.altium.com/documentation/altium-designer/schematic/placed-components) distinguishes the current model, the available associations and where a model was found. During migration the schematic can name an old library while the PCB contains a placed land pattern that was actually routed. A library nickname, item name or equal pad count alone cannot establish correspondence.

Preserve the schematic request and the embedded identity separately. Use the physical owner's identity to resolve board lettering. Validate the local binding against contacts and keep the original discrepancy inspectable offline. Never substitute an external library item on name alone. Treat disagreement about the electrical membership of contacts as a conflict requiring resolution before publishing a paired project.

A footprint unit describes a named set of members. Multiple units can share supply pins without creating another physical component. Retain these sets separately from schematic gates, legal swaps and internal connections. Unresolved membership needs review. It grants no electrical connectivity.
