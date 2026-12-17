# 0050 · Bind placement to PCB identities and materialize generated copper

Accepted 2026-12-17. Extends [0045](0045-layer-stack.md) and [0049](0049-local-routing-edits.md).

Store optional placement data in Board/Data field 12. Omit it for unconfigured boards. Reference board component IDs for rooms, locks and height, and board pad IDs for inner land overrides. Use the existing logical component and repeated instance identities to pair channels. Derive net correspondence from actual pads and reject ambiguous mappings. Avoid inferring equivalence from printed references.

The desktop preview and revision-checked MCP transaction use the same engine operation. Materialize ordinary tracks and vias so manual edits, undo, DRC, save, export and independent inspection continue through existing paths. Generated copper has no persistent parent linkage. Moving a package later requires the usual connection review. Generate editable custom parts with explicit process windows and plated slots. Keep removal of unconnected inner flashes conservative and confined to CAM. Preserve the original clearance envelope and hole.

[Public references, alternatives and limits](../specs/pcb-placement.md#reference-boundary) reviewed 2026-12-17. Automatic routing and exact IPC pattern calculation are separate decisions.
