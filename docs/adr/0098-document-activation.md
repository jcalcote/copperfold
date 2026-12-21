# 0098 · Keep document identity independent of tab order

Accepted 2026-12-21 · [R02b1](../specs/retro-02-documents.md)

A designer can focus a closed member in Projects while editing a different document. The document list can change through an attached session. A drawing at the previous index may now refer to different work. A visible constraints editor may also be backed by the project or PCB without constituting another file.

Use stable member identity for open drawings and child sheets. Resolve view actions to the specific document or constraint draft before saving, closing or activating. Keep the original opening order distinct from activation history and the last-active toggle. Prune removed entries, clear navigation on project change and preserve independent sheet cameras. Restoring history must never resurrect a removed document. A closed member's context command addresses that member. An active editor command addresses the visible view.

Keep view state local to the desktop. Persist behavior preferences separately from the design. Reading a different sheet must not change design bytes or advance the engine revision. Multi-project work will need the project owner as part of the identity because copies can share document UUIDs.
