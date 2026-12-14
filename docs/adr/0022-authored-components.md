# 0022. Project-owned component drafts

Accepted 2026-12-14

Custom parts need a coherent symbol, footprint and model mapping before placement. Keep drafts isolated from the project until one engine command validates both libraries. Reuse the library part representation and import transaction. Save the component identity and revision in its origin record. Reject stale replacements and require new identities for edits that could change placed connections. Portable copies receive independent identifiers.

Store editable body dimensions in an optional symbol record field alongside the existing linked footprint and SPICE assets. Both 3D preview and STL output use the same generated mesh. The native dimensions remain authoritative. Model mapping hints are suggestions for review. Experiments keep independent assignments.

This preserves current project layout and Git scope. Older software may drop optional data on resave. Users must keep backups before editing with older versions. See [component authoring](../specs/component-authoring.md).
