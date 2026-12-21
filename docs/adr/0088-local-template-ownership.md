# 0088 · Reuse local PCB projects without sharing file ownership

Accepted 2026-12-21 · [R01d1](../specs/retro-01-templates.md)

Recognize saved native projects in the user's template directory without a separate registry. Discovery gives no ownership over adjacent files. Require a closed source, verify the preview again before publishing, and create a separate project with its own identity. Preserve document and object IDs within that new scope. Update project-bound rules and drawing source stamps without making an already stale drawing appear current.

Substitute `[ProjectName]` once in document filenames. Keep source contents intact unless a native reference must change. Carry required local dependencies, let the designer choose supporting files and omit history, repository internals and generated products. The designer still needs to check the content of selected files before sharing.

A local template can share its directory or libraries. Delete acts on the confirmed manifest alone. Editing requires an isolated project. File operations have immediate effects independent of preference changes. These local choices protect shared files while retaining a path to edit or remove templates.
