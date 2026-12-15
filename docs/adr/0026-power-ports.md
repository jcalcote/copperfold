# 0026 · Schematic identifiers for power ports

Accepted 2026-12-15

Power ports share the existing label identity, anchor, sheet ownership and editing operations. Store their style and rotation explicitly. A typed port survives save, undo, copy, rotation and import without allocating library or PCB parts. Keep old labels unchanged until the user explicitly selects a style.

Use exact matching for names in the power-port namespace, including implicit supply and label lookups. Preserve ordinary case-folded behavior elsewhere. Compile connectivity before resolving flag anchors. This prevents an ERC annotation from joining crossing wires or connecting everything called PWR_FLAG. A flag affects only the optional undriven-net check.

[Specification and scope](../specs/power-ports.md)
