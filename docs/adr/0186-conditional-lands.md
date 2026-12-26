# 0186. Separate drill span from conditional copper lands

Accepted 2026-12-26 for [M12 Q7](../specs/013-m12.md). Extends [0136](0136-unassigned-through-vias.md) and [0181](0181-migration-process.md).

A plated hole can traverse a layer where the source plot contains no copper ring. Treating every physical layer as a land adds copper. Keeping only flashed layers as the span can lose a drill or a legal routing endpoint.

Keep physical span, bore, process and surface protection on the via or pad. Store conditional land intent by object identity on the board. Preserve the source distinction between absent and empty zone declarations and keep a per-layer record of which declarations a repour or edit superseded. Use actual non-zone contacts and the applicable fill state to resolve copper. Preserve start/end-only restrictions when choosing targets. Continue to use physical holes for drill files and clearance checks. Layer mapping and history must carry these choices together.

An unassigned imported via can carry its process, exact drill and partial span on the board primitive. Its identity survives assignment. Never invent a shared net for disconnected tools. Missing policies in older documents preserve ordinary behavior. Readers that do not understand the policies cannot be trusted to regenerate manufacturing files from affected boards.

See the [KiCad and Altium references](../specs/013-m12.md) and [plot and interaction evidence](../verification/013-m12.md).
