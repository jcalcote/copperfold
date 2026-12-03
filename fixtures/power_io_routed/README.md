# Routed Power IO software fixture

This is a separate, completed copy of [`fixtures/power_io`](../power_io). The original still has an empty PCB for the Update PCB journey. This copy has the revised orthogonal schematic plus 17 placed PCB components, 35 pads, seven connected nets, 35 tracks, and eight vias on a 50 × 30 mm two-layer board. Every track segment is horizontal, vertical, or 45 degrees. The shared engine reports zero ERC and DRC findings with the rules saved in this fixture. This is software acceptance geometry, not a fabrication-ready electrical design or manufacturing footprint review.

[`footprint_geometry.json`](footprint_geometry.json) lists every library pad in millimeters. [`board_layout.json`](board_layout.json) lists placement, pad membership, track vertices, and vias in millimeters. `SHA256SUMS` pins these readable exports and the exact native document bytes. The repository test reopens the board, checks its graph and DRC, and verifies that a no-edit save keeps the PCB bytes unchanged.

`outputs/` contains a generated Output Job with `validation_status: passed`. [`scripts/verify_outputs.py`](../../scripts/verify_outputs.py) uses an independent Gerber/Excellon parser and checks the generated files against the manifest hashes. Passing this limited rule set does not certify manufacturability.

The fixture-only builder is [`build_power_io_routed.rs`](../../crates/eda-engine/examples/build_power_io_routed.rs). It starts from an empty copy, applies the engine's ECO, places parts, and uses geometry-checked path search to create the golden routes through engine commands. It is not an interactive or product autorouter. The builder refuses to reroute an already populated PCB; use a fresh copy of the empty fixture when regenerating.


Enabling the newer 0.25 mm hole-to-hole rule on a copy reveals two pairs of coincident GND vias and two spacing findings at U2. The desktop cleanup removes the exact duplicates. The verification copy also changed the drills at (40, 15.5) and (40, 16) mm to 0.25 mm, kept the lands at 0.60 mm, and passed the expanded DRC. The frozen documents above retain eight vias for replaying the original workflows. [Drill checks and cleanup](../../docs/verification/power-io-editing/README.md#check-drill-spacing-and-mechanical-hole-edge-clearance)
