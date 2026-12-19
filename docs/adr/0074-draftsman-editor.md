# 0074 · Give drawings their own editor tabs

Accepted 2026-12-19 · [Public reference audit](../plans/draftsman-audit.md) · [Contract](../specs/technical-documentation.md)

The original combined workspace conflated document editing, job settings and immediate print. The public tutorial creates a source document in the design space. Adopt ordinary tabs, Projects and Properties, with the standard command history and save and close controls. Use the existing child window for a snapshot of the print source. Allow writes to output profiles only from job configuration. Printer selection stays local.

Retain [0072](0072-technical-drawing.md) storage for existing projects. All drawings have the same save and discard boundary. Use book ordinals only inside the current session and close affected tabs when removing a document through Projects. Independent files require durable drawing IDs, migration and job references. Do not infer identity from display titles.
