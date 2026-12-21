# 0096 · Choose the constraints workflow at project creation

Accepted 2026-12-21 · [R01e](../specs/retro-01-constraint-mode.md)

A designer may set requirements before a board exists. A routed board may already have local exceptions. Saving a schematic must never silently replace those exceptions.

Keep the editor choice with the project. A local preference initializes new choices. A legacy file without a choice keeps the original mixed interface. The one-way Rules migration changes presentation while retaining native data and effective constraints. Preserve compatibility when templating older designs.

Maintain separate schematic and PCB drafts and use the existing project manifest for source requirements. Make the source accessible in Projects. Transfer the reviewed source through ECO to the PCB under stable ownership, retaining independent local overrides. Block stale synchronization, including from another client, when edits would be ambiguous. Expose unavailable comparisons as such even when there are zero changes to display.

Source membership follows connectivity. A safe net rename may retain membership. A changed pin set needs review. Expose effective limits through the shared resolver so routing and DRC agree after save, reopen and migration.
