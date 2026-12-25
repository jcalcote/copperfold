# 0172 · Keep editable board strings and component captions

2026-12-25 · [M8M](../specs/013-m08m.md) · [Public reference](https://www.altium.com/documentation/altium-designer/pcb/text-objects)

PCB Comment, named fields and free strings can depend on the same text parameters even when they belong to different owners. Use a project-owned snapshot of board and project values. Preserve the imported expression separately from current edits. Keep physical component captions distinct from purchasing data and shared library geometry so using the same footprint in two channels does not force matching comments. Retain the existing designator controller.

A converted expression that cannot resolve must remain discoverable. Block the affected film until the designer repairs or explicitly hides it. This protects the production handoff from both invisible omissions and printed error strings. Stroke substitution changes exact letter contours. Compare generated films independently. Copper lettering needs its own material and clearance review in M8M2.
