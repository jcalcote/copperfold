# 0042. Keep authored copper boundaries independent of repouring

Accepted 2026-12-16.

A designer may deliberately draw a wide bus or a shield. Moving a nearby part must leave the authored metal intact. Store fills and solid regions as board objects with stable IDs, a copper layer, an optional net, a geometric lock and a simple boundary. Keep the fill kind so its handles preserve a rectangle. Record the resolved net once. On subsequent moves retain the assignment and diagnose conflicts. See the [public reference and desktop behavior](../specs/fixed-copper.md).

Use the existing positive-region geometry for clearance, plotting, 3D and pour exclusion. For connectivity, join pads, vias, tracks, fixed shapes and surviving poured islands through actual same-net contacts on a common layer. Explicitly unassigned areas cannot complete an airwire. Keeping geometry independent of the polygon manager lets the user shelve every pour without losing fixed copper.

On ambiguous automatic adoption, refuse the edit and allow explicit assignment. A designer can deliberately create an overlap for subsequent DRC review. The PCB codec writes a required record for each shape so an unaware reader can detect unsupported electrical geometry.
