# 0076 · Drawing references and publication checks

Accepted 2026-12-19 · [Review](../verification/0.9.0-draftsman.md) · [Technical documentation](../specs/technical-documentation.md)

The initial drawing implementation could produce a plausible PDF after clicks on unrelated features, or omit source rows without notice. The same book can arrive from the desktop, a template or automation.

Keep unfinished picks in the editor. Store the chosen view and ordered feature keys on completion. Resolve them against the visible geometry at publication. Use board coordinates for individual edges and vertices because the outline has no persistent segment IDs. Editing those coordinates can require reattachment. Retain explicit envelope dimensions for overall size. Component callouts require consistent schematic and PCB identities and a common variant BOM row.

Derive drill keys and schedules from NC programs including their spans and routed slots. Check annotation, cell and note bounds using the output font and SVG transforms. Check continued ranges over the whole document by kind and table ID. A deliberate extract carries a visible subset label. These checks can block older documents until their author corrects them. They do not detect every object collision.

Keep the version 1 extension readable with defaulted table fields. Normalize template destinations before non-replacing publication. Preserve reusable manual content and reset revision history, metadata and source-specific references.
