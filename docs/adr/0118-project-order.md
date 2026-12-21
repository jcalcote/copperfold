# 0118 · Preserve member addition order independently of panel arrangement

Accepted 2026-12-21 · [IN1 and IN4](../specs/retro-03-insight.md)

Project previews and position numbers need the sequence in which members joined a project. Manifest sections serialize by key, drawing publication has its own order, and users can rearrange the tree. None is sufficient to recover chronology.

Persist a separate sequence of stable member IDs in the manifest. Include attachments and documents that have no thumbnail so that displaying a subset never renumbers the project. Renaming keeps position. Rejoining after removal appends. Reconcile changes in the same transaction as membership. Keep sort, filtering, thumbnail cache and hover state outside the design.

For older projects use the existing manual order followed by remaining IDs in deterministic order. This approximation cannot reconstruct missing history. Freeze it before changing membership or manual arrangement. Merely inspecting an old project must not migrate it or create a pending save. Older strict readers may reject a manifest carrying the new field. Include that limitation in compatibility checks.
