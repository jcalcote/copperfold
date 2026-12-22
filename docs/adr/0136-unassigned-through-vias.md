# 0136. Preserve the identity of a manual via without assigning a net

Accepted 2026-12-22. Extends [0044](0044-board-primitives.md) for [V06](../specs/retro-v06-primitives.md).

A through via on empty board space still needs land, drill, mask, keepout and clearance geometry. Introducing a placeholder electrical net would give unrelated objects a common identity and make them route targets.

Use a via in the required board primitive list while unassigned. Use the existing routed via collection when assigned. Transfer the same ID atomically on assignment and removal, preserving the bore, diameter, position, tenting and lock protections. Commands and history operate on one board. Readers must validate the two representations and must not silently drop the hole. Unassigned through vias never supply a named routing target. Old validators requiring a net can reject such files. Restrict unassignment to representations that retain the manufacturing information.
