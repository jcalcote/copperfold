# 0141 · Separate room geometry, membership and routing ownership

2026-12-22 · Extends [0050](0050-placement.md). [Public Rooms documentation](https://www.altium.com/documentation/altium-designer/pcb/rooms) · [V11](../specs/retro-v11-rooms.md).

A shared supply can serve several channels and pass through a room without connecting to a member. Translating every segment with endpoints inside the room could copy a neighbor's routing or a path that crosses the outside of a concave boundary.

For routed room operations, establish ownership by physical connectivity to member pads and check containment along the route. Refuse ambiguous branches and unsupported copper. Copy to corresponding logical members with compatible physical mappings. Preserve the destination identities and derive the destination nets from those pads. A source room's first vertex provides the translation datum. This restricts which differently oriented channels can be copied. It keeps the existing translation workflow deterministic.

The PCB records a boundary lock separately from a requirement that members move together. Component position locks still apply to a whole-room operation. Copperfold requires explicit unlock for a protected boundary. A confirmation prompt could be missed during a chain of automated edits. A KiCad placement area remains a placement aid and does not acquire a clearance or containment rule on import.
