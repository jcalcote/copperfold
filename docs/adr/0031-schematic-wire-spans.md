# 0031 · Edit and normalize schematic wire spans

Accepted 2026-12-16

Altium's [wire editing guide](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity) describes red segment handles, junction-limited deletion and merging after branch removal. Its [schematic preferences](https://www.altium.com/documentation/altium-designer/preferences/schematic) describe overlap cleanup. Reviewed 2026-12-15. Copperfold needs these interactions even when a drag creates temporary bridge wires.

Retain native polylines. A selectable span is identified by its wire ID, original edge index and two ordered native points. Derive the boundaries from explicit and automatic junctions. Validate the selection against current geometry and remove all selected spans in one transaction. Preserve the original ID on the first surviving piece.

Use the existing exact integer connectivity test for all angles. Manual corner restrictions belong to the placement tool. A crossing needs an electrical node to join. Intersections alone never create nodes. Auto Wire shares drag obstacle data and fails closed when its bounded candidates are blocked.

Normalize touched runs before recording history. Preserve protected endpoints and reject cleanup that changes physical islands. A subsumed wire ID may disappear. Clients refresh their selections from the resulting revision. The desktop passes Optimize Wires & Buses with each edit, while CLI and MCP default to cleanup. No project-wide rewrite is performed on load. The indexed port-facing field is optional and unrelated to net direction.
