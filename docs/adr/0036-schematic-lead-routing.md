# 0036 · Route a dragged lead to its first fixed node

Accepted 2026-12-16

Altium's [Schematic Preferences](https://www.altium.com/documentation/altium-designer/preferences/schematic) and [Creating Circuit Connectivity](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity), reviewed 2026-12-16, describe connected orthogonal dragging, wire cleanup and junction behavior. They do not specify a path scoring algorithm. Copperfold uses the first fixed electrical attachment along the lead as the limit for rerouting.

Previously, dragging a port appended a wire to its former location. Moving a connected selection stretched the first segment up to the old bend. Neither approach could reliably remove accumulated detours across successive drops.

Use the shared connected selection planner for port previews and commits, including MCP, and for ordinary component translations. Traverse the original drawing from the moving tip, testing each edge for interior contacts before advancing through an elbow. Preserve the fixed remainder. Rank bounded orthogonal candidates by length, bends and exit directions, using crossing count to break ties. A port directly on a stationary pin or branch may need a new lead.

When joining records, retain the moving wire ID and report retired IDs. Compare physical islands before and after, excluding only consumed wire IDs from the original signature and generated bridges from the new one. Reject changed connections. Keep the whole edit in one undo transaction. No native data migration or project-wide cleanup is required.

## Clarification · 2026-12-17

An ordinary label attached only to the interior of a moving wire names that wire without fixing its route. Determine attachment from the original geometry, route the lead once, then transfer the label in the same transaction. Two adjacent legs of one elbow share the attachment. Keeping a label as an intermediate waypoint until the ends aligned produced unnecessary detours in the Bus Demo. See [interaction policy and sources](../specs/ui.md#labels-during-connected-drag--2026-12-17).
