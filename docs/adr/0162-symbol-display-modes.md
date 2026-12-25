# 0162. Separate a placed symbol's drawing from the placement default

2026-12-24 · [M8J and dated public references](../specs/013-m08j.md) · IO-001/002/005

Use the existing symbol family, part number and display style even for a one-part family with several drawings. Expand common KiCad blocks on their matching axes. Each drawing owns its own graphic and pin IDs. A placed component stores the exact drawing through its symbol ID. It retains its original occurrence and physical package IDs when switching. The family root owns the optional style for later placements. With no saved choice, prefer Normal. Separate board-local footprint definitions retain independent families even when the source library names match.

Symbols/Data record 20 gains required JSON field 23 only when it has display metadata. This stores the source style name, placement preference, imported placement value, private geometry, private annotations and unsupported private source fragments. Existing records read with empty metadata. An older reader must stop on the required field. Private primitives are brought into a temporary drawing only in library views. They never enter the placed symbol geometry, selection bounds or plots.

Use a numbered terminal within the same family and part as the correspondence between views. Require matching name, role, sharing, visibility, hidden network, required status and extra pads. Translate pin references in existing bindings and swap settings. Retain the original mapped lands, including user swaps. Compare physical islands, direct contacts and compiled names across repeated occurrences after dragging wires and directly attached labels. Reject the entire command when that comparison fails. Use the equivalent Normal section to compute simulation revision evidence so that a change of drawing alone keeps the model link.

Resolve polygon interiors by even-odd winding. Draw the original pen path independently whenever the simple native region cannot also describe the pen. Triangulate holes without stroking mesh edges. A path with no interior retains its pen, including the round cap of coincident endpoints.

[Regression controls](../../crates/eda-engine/tests/kicad_modes.rs) · [Review](../verification/013-m08j.md)
