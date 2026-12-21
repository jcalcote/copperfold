# 0115 · Repair project members in the owning session

Accepted 2026-12-21 · [Recovery D](../specs/retro-02-recovery.md)

When a recorded design file disappears, retain its membership, identity and owner. A partial decode allows inspection. It cannot establish a complete net map or authorize ordinary edits. Fence operations that rely on the absent design until the session can validate the full set. Missing optional attachments affect the operations that need their bytes. An unresolved save journal takes priority.

Review repairs together. Distinguish a file returning to its original path, a move inside the project, an external source to copy and a Git index restore. Preserve unrelated staged changes. Keep external replacements inside the project so reopening does not depend on the original source. Check paths, ownership, identities and reviewed bytes again before applying. A stale repair needs a fresh review.

Publish whole replacement files without overwriting newly arrived data. Publish membership changes last. An interruption can leave some restored files visible. Reinspect remaining paths on retry. A dirty session requires recovery consistent with its saved baseline so the user keeps unsaved edits.

[Altium missing document management](https://www.altium.com/documentation/altium-designer/managing-project-documents), read 2026-12-21, supplies the interaction reference. The recovery guarantees follow Copperfold's native storage and session model.
