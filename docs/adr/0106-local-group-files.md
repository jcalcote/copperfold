# 0106 · Keep project group membership separate from editor state

Accepted 2026-12-21 · [G2, G4](../specs/retro-02-groups.md) · [open sessions](0105-open-project-sessions.md)

A group can travel with a set of local projects. A user's tabs, current document and recently visited locations belong to that user. Save only an ordered manifest list and format version in a local JSON `.edagroup`. Use relative references when possible. Another user opening the group needs the same relative layout or appropriate access to absolute references across volumes. No credentials or automatic downloads.

Persist layout and close history in user settings. Distinguish the last opened projects in the picker from recently closed items. Use the owning path and persistent design identity to resolve restored tabs. Live session IDs expire at shutdown.

Before replacing the current group, validate the target, collect pending decisions and repeat validation following saves. A live host for a shared member can keep its writer lock while fresh editor views are established. Advance the revision for clients so a stale edit cannot be replayed against reopened data. A failed attempt must preserve unsaved work and report any earlier successful saves.
