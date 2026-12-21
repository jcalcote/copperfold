# 0101 · Reserve standalone edits before changing a native file

Accepted 2026-12-21 · [Independent edits E1–4](../specs/retro-02-edit-files.md) · extends [0100](0100-free-document-ownership.md)

Opening a file for inspection and starting an edit confer different rights. A background project can save without a visible window. Recognizing the active desktop project alone would allow two independent histories to replace the same file.

Use cooperative reservations across desktop and background processes. Reserve members before loading a project and check the membership read. An independent editor needs exclusive ownership to modify a supported file. Protect the canonical path across replacement and check physical identity for aliases. Recheck owner manifests, links and source bytes before publishing. Fail closed on ambiguous ownership and support a separate unused destination. This cannot exclude a nonparticipating external program racing the final filesystem operation.

Keep undo, saved content and dirty state local to each free editor. Use the existing geometry engine only with available dependencies. Do not borrow models or rules from an open project. Archive previous bytes separately by path and document ID. A rename followed by a failed durability check may already be visible. Report uncertainty, keep the draft and revalidate before retrying. Mixed operations that cannot stage destructive choices safely must stop before discarding edits.
