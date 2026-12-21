# 0097 · Preserve dirty work until a project switch succeeds

Accepted 2026-12-21 · [R02a](../specs/retro-02-open.md)

A designer switching projects can choose to save the sheet and abandon a layout experiment. If the destination cannot load, the original project is still on screen. Previously the experiment had already disappeared. A second risk is losing a write from an attached client during the switch.

Separate the decision to save from the decision to retire the old session. Write the selected documents and preserve the other edits until the destination is ready. Reject a stale decision under the same serialization used for other edits. Once the owner commits to closing, reject further writes. Protect a newly prepared session from edits before activation. Closing a secondary view must respect the existing owner. Keep the per-document save and recovery model. No cross-project rollback of completed saves.

Opening and closing produce separate local history events. Preserve earlier opening history without inventing closure events. Neither history belongs in source control or project data. A history failure must be visible and must not undo a successful project change.
