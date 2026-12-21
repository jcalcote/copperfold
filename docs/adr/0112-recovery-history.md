# 0112 · Separate crash recovery from save history

Accepted 2026-12-21 · [Recovery](../specs/retro-02-recovery.md) · [Storage](../specs/native-files.md)

A user who has not saved needs the latest edited state. A user undoing a bad save needs its predecessor. Use independent stores and policies for those jobs.

The visible desktop takes periodic recovery copies of changed documents. Keep each session's slots separate so a new writer cannot displace a recovery source before the designer sees it. Extract to a separate name. Isolated files may need a matching manifest and libraries to resume editing.

The native predecessor remains a precondition for replacing an existing saved file. Secondary ZIP publication and expiry follow replacements. A secondary failure produces a warning and retains retry information. The new working file is already saved. Keep at least the ten newest ordinary versions. Protect new native predecessors for thirty days and retain older unindexed archives conservatively. This costs space, especially after moving a project. Do not infer that an unreferenced file is disposable.

[Backup and Local History](https://www.altium.com/documentation/altium-designer/preferences/data-management) and [Storage Manager](https://www.altium.com/documentation/altium-designer/using-external-version-control/storage-manager-panel) reviewed 2026-12-21 supply the interactions. The native archive, ownership checks and retry mechanism are local decisions.
