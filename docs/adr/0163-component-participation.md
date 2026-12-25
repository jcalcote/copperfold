# 0163. Keep PCB, purchase, population and simulation choices independent

2026-12-24 · [M8J2 and dated public references](../specs/013-m08j2.md) · IO-001/002 · DC-437

An electrical device can live outside the PCB and still connect to the circuit. Compile all schematic terminals before projecting the eligible contacts into board requirements, matching and ECO. A package retains its footprint and bindings when the user changes Type. Require a valid mapping to resume board transfer. A role edit alone cannot remove PCB objects. Changes to synchronized placements go through the reviewed ECO.

Keep board transfer, BOM and base fitting on the physical package. Store simulation exclusion on each unit. Apply it alongside the simulation setup's document, mask and variant filters. Base DNP changes assembly output without excluding the electrical model. An explicit Fitted override on a base DNP part writes `refit.<package UUID> = 1` in the variant section. This conflicts with `not_fitted`. Reset removes the override and restores inheritance.

Schematic Main record 2 uses required JSON field 12 for part options with new participation flags or source metadata. Field 11 remains readable and writable for existing options. Reject records containing both fields. A reader unaware of field 12 must stop before it can lose source data or silently put an off-board part on the PCB. Missing new booleans default to false. Pinless Mechanical and Graphical artwork remains exempt from electrical transfer even with the default flags.

[Import behavior](../specs/kicad-project-import.md#component-participation) · [Pair and repeated sheets](../../crates/eda-engine/tests/kicad_names.rs) · [Split package](../../crates/eda-engine/tests/kicad_project.rs)
