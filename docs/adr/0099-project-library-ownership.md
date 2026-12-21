# 0099 · Keep library members under project ownership

Accepted 2026-12-21 · [R02b2](../specs/retro-02-libraries.md)

Opening a library in Projects must show the session's current definitions, including edits that have yet to reach disk. Reading the file again in a standalone editor would show stale data and permit a second writer. A symbol can also represent one gate in a package or share a footprint with other definitions. Even identical display names can refer to different parts.

Resolve project membership before standalone editing. Store selection by identity and maintain separate per-library browsing state. Resolve an editable pair through its explicit model link. Refuse changes that cannot preserve existing component identities, pins and pads. Browsing an imported model does not grant permission to replace its definition.

For project-owned pairs, submit edits to the shared engine together. Keep editor submission distinct from writing the project to disk. Refuse operations that would silently save or discard half a changed pair. Save All still follows the per-document journal and local history policy. This does not give a project-wide atomic save.

Independent native library files remain useful for authoring. Their existence does not make project library files independent while their owning project is open. Later work on free documents and multiple projects must check all active owners before opening a new editor.
