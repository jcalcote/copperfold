# 0100 · Separate document identity from project membership

Accepted 2026-12-21 · [General Open](../specs/retro-02-files.md)

A copied schematic can share a filename, document UUID and all object IDs with a currently edited project. A different path can also designate the same physical file. These cases require opposite outcomes. Editing the existing member by opening its alias must preserve the user's unsaved edits. Opening a separate copy must not silently give it the project's context or writer.

Use physical file identity together with a canonical path reservation to recognize existing owners. Keep a separate desktop tab identity for each independent file. Resolve the active project first in a mixed request. Preserve prior tabs on failed handoff. Reconcile newly owned paths before showing the new project. Standalone library editing must respect the same reservations. These are cooperative desktop safeguards. External applications can still replace files.

An inspection tab holds a read-only snapshot. Communicate when to reopen it. Display intrinsic geometry and stored definitions, with missing dependencies explicit. A component instance in a schematic stores its own location and references a symbol in another file. Project libraries do not belong to the independent copy merely because their IDs match. No fabrication, validation or editing commands should run on the underlying project from a free view.

Independent editing and adding a document to a project require additional checks before writing. The document must either be self-contained or identify an owner that can account for its dependencies. File → Open alone never adds to a manifest.
