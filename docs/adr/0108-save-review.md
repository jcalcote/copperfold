# 0108 · Review linked changes before saving or closing

Accepted 2026-12-21 · [S1 and S2](../specs/retro-02-save.md) · [live sessions](0105-open-project-sessions.md)

A schematic can refer to pins it acquired from another project in the same edit. Saving just its new components may leave a file that cannot reopen with the saved library. Discarding just the changed library may leave components with no definition. The owner must decide which documents can stand alone.

Resolve the requested scope against the live session and the saved design. Explain required companion changes before asking the user to make decisions. Keep unrelated changes out of selective operations. Collect decisions before executing, reject contradictory choices, recheck the owner revision and retain unresolved work on failure. Preserve independent saves already completed. A category identifies requested documents. Dependencies can cross categories.

The original MCP save tools take the current state of the addressed owner. Keep those calls working. Accept an optional expected_revision for clients that intend to save reviewed changes only. If present it must match both session and sequence under the owner lock. Missing, malformed and stale are different cases. Never silently drop an invalid guard. An agent saving one document cannot authorize an implicit save of another.

Preserve the historical document_add → document_save path exercised by scripts/smoke_mcp.py. A single named addition needs its initial membership written to become a document. This is part of first publication. It cannot sweep in unrelated drafts, library edits or user changes. An unnamed draft still requires naming in the desktop.

A revision guard alone cannot authorize a discard after a failed save. An attached writer may have updated part of a linked set without changing the design revision. Inspect the outstanding save record while holding the owner lock before discard or retirement. Keep the retry available. Likewise, applying a reviewed constraint draft may advance the revision. Carry forward only the exact revision returned by that operation. A refresh may include additional unreviewed edits.
