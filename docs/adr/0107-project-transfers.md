# 0107 · Transfer project sources and symbols independently

Accepted 2026-12-21 · [G6](../specs/retro-02-groups.md) · [independent sources](0104-independent-schematic-roots.md)

Two open projects may share persistent design identifiers. An edit in one must remain independent of the other. Automatic categorization and the most recently active schematic follow the Projects and SCH Library references under G6.

Use Copy as the default for a cross-project drag. Explicit Move commits the destination copy before excluding the original from the source, preserving the original file. If exclusion fails, identify the remaining original and tell the user to exclude it after resolving the cause. There is no project-spanning undo or atomic save. Review both consequences before moving.

For a library placement resolve the target by session and sheet. At click validate both source and target. Acquire the logical definition with its physical terminal numbers as part of the same undoable placement. Keep the source library ID and basename for display. Never load assets implicitly by that basename. Reject divergent meanings for an existing identity. The user must assign a compatible footprint before PCB transfer. Newly acquired symbols, sheet and project provenance need a coordinated Save All.
