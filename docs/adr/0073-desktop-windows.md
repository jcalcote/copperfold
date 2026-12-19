# 0073 · Desktop windows

Accepted 2026-12-19 · [Environment contract](../specs/design-environment.md#window-policy)

Use the central design space for persistent documents, the dock system for contextual panels, a modeless tool window for a task that needs continued canvas access, and a centered modal dialog for a bounded decision. Use a shared native child viewport when a workspace needs independent positioning or a second display. Print is the first user. [ADR 0074](0074-draftsman-editor.md) corrects the initial combined workspace. New editors should reuse tabs. A custom overlay is appropriate for an in-canvas affordance such as the Active Bar. Platform file and print choosers remain native.

Route egui window and modal construction through desktop/surface.rs. Keep the document's transaction, discard protection, keyboard scope and session owner independent of presentation. Track exceptions in the environment specification. This policy provides common controls without converting tools that require access to the editor into blocking dialogs.
