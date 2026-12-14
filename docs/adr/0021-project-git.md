# 0021. Git for project revisions

Accepted 2026-12-14

A single design edit can span binary documents and local libraries. Rolling document history cannot identify a complete manufactured revision.

Use installed Git with ordinary worktrees. Run operations through the project owner, preserving desktop and agent concurrency checks. Keep the native source files authoritative and store no repository metadata in the manifest. Scope commits to reviewed project paths. Never silently synchronize. Detect external native changes by content before saving. Use Git objects for historical reads and release generation. Restore or integrate validated design changes through editor undo. Keep Git conflict resolution explicit.

This adds a Git dependency for version control, hashing costs for external-change detection and a conservative clean-tree requirement for checkout. Existing project formats remain readable. Remote credentials and advanced history operations stay with Git. See the [workflow and public references](../specs/version-control.md).
