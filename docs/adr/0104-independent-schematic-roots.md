# 0104 · Preserve independent sheets when adding project members

Accepted 2026-12-21 · [R02b4 B](../specs/retro-02-membership.md) · [native files](../specs/native-files.md)

Moving an existing schematic into a project does not establish a parent sheet or authorize Copperfold to edit a designer's wiring. Two sheets added to a board project can be peers. A file's display position also cannot determine its electrical scope.

Keep a stable primary document identity for independent roots. Store each sheet as a standalone native document. Reconstruct the owning aggregate on load and keep per-file identity and revision. Mark the scope explicitly for independent sets so opening an older design does not reinterpret existing labels. Derive Automatic from the current project contents, including edits and history traversal. Review the affected pin groups before publishing a transfer. Disallow mixed structures that cannot preserve their electrical meaning.

Reconcile embedded symbols by stable identity and content. Preserve attribution and leave unbound packages unbound. Membership changes must not overwrite an existing library or require the previous source to reopen the design. A library edit must persist its current definitions and must not resurrect an older cached symbol.

Publish membership under exclusive project ownership with the same recovery boundary as supporting files. Existing files remain unchanged on exclusion. An open excluded member leaves the project editor only after publication. Disclosing loss of obsolete undo history is required before a transfer that invalidates history.

New definitions added alongside an existing library travel in a revision-bound manifest supplement until written by a library save. If the pair leaves the project before integration, keep the supplement dormant. Reactivate it only for the original two identities and matching file digests. This preserves the original file bytes on exclusion. A separate project receiving those files alone cannot obtain the dormant definitions.
