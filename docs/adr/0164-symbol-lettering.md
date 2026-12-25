# 0164. Keep field placement independent of electrical identity

2026-12-25 · [M8J3](../specs/013-m08j3.md) · [Import behavior](../specs/kicad-project-import.md#symbol-lettering-and-parameter-overrides)

Store the library's field defaults and per-pin lettering in SymbolDisplay. Key lettering by stable pin ID. Use the current native lead or linked imported stroke and the inversion diameter. Retain the source direction and length for pins without a lead. When duplicating a definition, remap both pin and stroke links. Resolve the pin's name and number from the pin itself. The custom type and position settings on one label leave the other label unchanged.

A component owns local field appearance overrides and a separate table of literal source values. Derive each field ID from its source property key and scope it to its owner. Changing the displayed name keeps selection and refresh linked to the original field. A library update supplies all missing defaults. Manual overrides remain until reset. Use the resolved field visibility for styled captions in General, the canvas and output. An eye change writes a local field override. For older files and callers retain per-component visibility flags and manual caption positions. Use native coordinates and the owner transform to preserve alignment through movement and reflection. The desktop, selection bounds and PDF share the alignment and font calculations. Retain native automatic captions for old projects.

Store the extended options in required schematic Main record 2 field 13. Read existing fields 11 and 12 and reject competing options. The library uses its existing strict display extension. Older readers must stop before they can discard manual placement, locks or custom parameter values. Neither display settings nor local caption edits supply a board connection.

[Placement and binding tests](../../crates/eda-engine/tests/kicad_names.rs) · [Library control](../../crates/eda-engine/tests/kicad_libraries.rs)
