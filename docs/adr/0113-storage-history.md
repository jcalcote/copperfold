# 0113 · Review history by event and owner

Accepted 2026-12-21 · [Storage Manager](../specs/retro-02-recovery.md) · [Recovery](0112-recovery-history.md)

A saved revision can have several physical artifacts. Different saves can also have identical contents. Key the history display and its actions by the owning design and save event. Check artifact identity and contents again before mutating stored history. Protect unresolved recovery and shared ownership. Labeling a version protects it from routine cleanup.

Keep design comparison read-only. A disk revert changes saved contents immediately, so it requires explicit review, valid target bytes, checked dependencies and a predecessor with recorded provenance. Preserve the monotonic session revision and discard stale undo operations. Restore to Editor remains the alternative for supported undoable edits.

Show local files alongside the project's registered documents. Ordinary folder paste leaves files unregistered. Scope file operations to the reviewed local paths, independent of Git staging. Deleting members needs a repair workflow for missing project sources.

[Altium Storage Manager](https://www.altium.com/documentation/altium-designer/using-external-version-control/storage-manager-panel) and [Differences](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized) checked 2026-12-21. Event identification, recovery ownership and undo boundaries are Copperfold decisions.
