# 0014. Compile physical channels from explicit sheet symbols

Accepted 2026-12-13. Extends [0012](0012-hierarchical-schematic-documents.md) and [0013](0013-physical-package-and-schematic-parts.md).

[Altium multi-channel design](https://www.altium.com/documentation/altium-designer/schematic/creating-multi-channel-design) documents a shared child file, explicit sheet symbols, physical channel tabs and channel-specific PCB links. We implement this form first because each occurrence can have a distinct port connection and an independent physical placement.

Keep the ownership tree for file history. Additional sibling symbols reference the same leaf document. Each owns its entries and designator. Editing or transferring individual objects into a compiled view would make the source ambiguous. Edit the source once and regenerate the physical views. Reject transfers across a repeated boundary and packages whose units span it.

Preserve the original occurrence's identifiers and references so that repeating a routed sheet leaves existing placements intact. For an additional occurrence, hash the sheet symbol UUID bytes followed by the logical object UUID bytes with SHA-256. Use the first 16 bytes with UUID version 8 and RFC variant bits. Apply this mapping consistently to occurrences, packages, bindings and schematic geometry. Library identities stay shared. This encoding and the original occurrence exception are Copperfold decisions. Display names and placement order have no effect on links.

Expand only in memory for electrical checks and ECO. The board stores ordinary component links, pads and nets. BOM and placement reporting enumerate physical packages. The first implementation trades temporary memory for reuse of the existing compiler. Indexed Repeat syntax, nested replication and stored per-instance physical annotations remain open.

### Imported annotations · 2026-12-13

[Altium board-level annotation](https://www.altium.com/documentation/altium-designer/schematic/creating-multi-channel-design) distinguishes logical component names from physical references. Imported sibling symbols store explicit overrides by source package ID. The first occurrence in case-insensitive designator order supplies the editable reference and common library geometry. Additional occurrences use their own saved references. New parts without an override retain the generated channel suffix. The override participates in Navigator, compiled views, PCB transfer and assembly. It never changes the link ID. The source filename can differ from every sheet symbol designator.

[Altium net naming](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity) derives a name from a pin when a connection has no identifier. Enable this fallback on converted sheets. It leaves the logical drawing free of generated labels and lets an explicit label take precedence. Existing native designs retain their previous unnamed-net policy. The KiCad PCB supplies package definitions and a comparison set. Never use pad assignments to construct or repair the schematic graph.
