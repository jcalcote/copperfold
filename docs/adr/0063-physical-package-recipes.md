# 0063 · Keep physical package revisions with the generated footprint

Accepted 2026-12-17

Electrical requirements belong to the schematic instance. A single symbol may have several approved housings, and two parts with identical lands can have different height or lead limits. Storing a body only on the symbol would give the wrong model to alternate footprints.

Use the project footprint UUID as the identity of a frozen physical variant. Include the family, generator revision, measured dimensions, drawing references, orientation and land settings in the deterministic key. Keep the recipe, terminal centers, mechanical envelope, pad arrays and final artwork together. The optional physical record uses existing footprint field 7. Old drawings need no reconstruction. Generate only on explicit configuration, keep the original when generating another revision, and refuse conflicting regeneration under an existing identity. An independently attached STEP model takes precedence in board rendering.

The reference plane is the mounting face. Terminal centers and body offsets use the footprint frame. The package generator maps physical terminals to numbered lands before placement, and the existing board transformation handles rotation and bottom placement. Never interpret the second in-plane dimension of PackageBody as mounted height.

Review a substitution before issuing a normal schematic change. The ECO controls when the board changes. This keeps undo, project history, the original board and other instances independent. Current screening uses conservative bounding boxes. It does not certify fit, manufacturer dimensions or IPC compliance.

[Altium footprint creation](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint) and [placement rules](https://www.altium.com/documentation/altium-designer/pcb-placement-rules) reviewed 2026-12-17. The local recipe format, radial examples and review workflow are Copperfold decisions. See [package contract](../specs/parametric-packaging.md).
