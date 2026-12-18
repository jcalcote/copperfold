# 0069 · Project-wide component updates

Accepted 2026-12-18 · [Component management](../specs/component-management.md#p11)

Use the entire logical design for library updates and ActiveBOM, even while the editor shows one sheet. Select a source instance once and list its physical occurrences. A shared sheet has one definition. Designers must see which channels will change before applying.

Resolve portable revisions by family, parent digest and version. Keep reviewed definitions in memory during comparison. Apply the selected plan against the same project revision in one engine transaction. A folder refresh discards the selection. The folder supplies candidates and never becomes a project dependency.

Distinguish revision updates from device replacements. Replacements require a complete terminal map and a connectivity check. Keep PCB edits in the existing ECO workflow. This preserves the separation of engineering, sourcing and physical implementation required by [0067](0067-independent-component-infrastructure.md). Future library providers can resolve additional revision sources behind the same comparison and review steps.
