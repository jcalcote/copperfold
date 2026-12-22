# 0124 · Keep paired solder settings on the placed pad

2026-12-21 · [R10 B2 and D7](../specs/retro-10-board.md)

A single expansion on a placed pad cannot distinguish different front and back solder openings, an intentionally tented opening and a disabled stencil. Store a paired override in field 12 of PCB Pads/Data record 42 only when needed. This required field uses JSON with two nullable native solder expansions, two tenting flags and one no-paste flag. An older reader that cannot interpret field 12 must reject the affected file. Old records retain their shared expansion without migration.

Use the footprint front and back as local faces. Flip them at placement when resolving the actual board film. Suppressing solder leaves paste unchanged. Positive artwork and explicitly drawn library windows retain their own geometry. A collapsed contraction and an intentionally suppressed opening are different DRC cases.

Ordinary shared edits, including the existing MCP expansion command, restore scalar behavior and clear the separate settings. Preserve the associated pad identity across ECO changes. A pure mounting bore remains a board mounting hole and does not introduce a net, electrical pad, or via.
