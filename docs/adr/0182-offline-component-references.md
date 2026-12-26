# 0182. Keep imported component references available for offline review

2026-12-25 · [M8T](../specs/013-m08t.md) · Builds on [simulation candidates](0019-simulation-assets.md) and [model ownership](0180-import-models.md).

KiCad components can refer to a local PDF, a library with several simulation definitions, an embedded file or an external site. Two placements can have different effective references even when they use the same symbol and filename. A machine that opens the converted project may never have had the original sources.

Keep bounded copies of referenced local and embedded files with the effective symbol in project storage. Keep link names, unresolved references and web addresses available for inspection. Web navigation, automatic retrieval, ambient library lookup and implicit program launch are outside the import path. An exported copy is a user-selected file. The native project has no continuing dependency on that copy.

Separate possession of source bytes, interpretation of a supported simulation candidate and user review of the terminal assignment. An unsupported definition can still be useful for inspection or repair. Its presence cannot enable execution. Keep model choices in existing experiments stable across library updates. Flag changes that need another review.

This uses more project storage and brings referenced material into backups and source control. Check redistribution terms before sharing an imported project. Compare actual bytes and effective ownership after relocating the project, and check for missing or unexpected references before relying on a model.
