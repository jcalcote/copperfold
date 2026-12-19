# 0072 · Technical drawing sources and PDF output

Accepted 2026-12-19 · [Reference review](../plans/0.9.0.md)

Store versioned editable drawing documents and print profiles in the project's Output Job extension. Use existing per-document save, revision checks, history and undo. This avoids introducing a second independently saved copy of board geometry. Unlike a separate Altium drawing file, drawings share the job's save boundary. Sheet graphics use millimetres from paper top left. Model references use native IDs and geometry. Save no preview caches. Invalidate published views after source changes and refuse unresolved associative references.

Compose generated vector pages once. Use the same geometry for desktop preview, direct PDF and job PDF. Preserve physical paper sizes and embedded text. Use OS print facilities through a PDF handoff. Desktop settings remain temporary unless explicitly applied to the job.
