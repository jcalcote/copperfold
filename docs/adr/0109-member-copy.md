# 0109 · Replace a document link or save an independent copy

Accepted 2026-12-21 · [S3 and B1–5](../specs/retro-02-save.md) · [source identities](0077-document-rename.md)

The user may want to continue editing a new file, keep a backup or rename the original. Each action has a different consequence for the original path. Use separate Save As, Save Copy As and Rename commands. Show the consequence before replacing a link. A displayed name alone cannot identify the target when two open projects are copies of one another.

Save As of a named member leaves the old file and switches its owner's project link. Keep the same logical ID and carry design history to the new path. In Copperfold the parent is written with that change to keep native projects self-contained and reopenable. Require prior resolution of unrelated manifest edits. Check the saved companions before switching, even when the live design has newer definitions.

A backup preserves the current content and leaves the original editor and its dirty state alone. A copied drawing or job can require project data to be usable. Describe those requirements without adopting a project based on matching IDs. Copying one file does not package a project.

Preserve the original and reserve destinations before publication. If a failure leaves it unclear which path the saved project references, verify the parent and both files before allowing further writes. Report unresolved paths and keep unsaved work available.

After a path change the destination folder may already contain local history for a different copy with identical persistent IDs. On first replacement give the member its own local archive under the owner and member IDs with a fresh token recorded in the native manifest extension. Copy available prior versions without sharing subsequent writes with the old file. Use that same association for listing, restore, saves, pruning and interrupted-save recovery. An offline copy without those optional archives starts with no local versions. It cannot pick up a same-ID sibling archive by accident.
