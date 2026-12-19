# Schematic editing and reuse

[Public references and scope, reviewed 2026-12-18](../plans/0.8.0.md). [Workflow evidence](workflow-matrix.md#s2s4--2026-12-18).

## S2–S4 · Editing

- With objects selected use Edit → Duplicate (Ctrl+R). Click or Enter places another independent copy in the current project. Space and Shift+Space rotate the preview. Escape or right-click stops repetition. Use the existing paste designator preference. Each placement has independent undo. Children of interface groups are excluded.
- Edit → Select → Connection follows electrical naming. Copperfold also offers Physical Connection after selecting a wire, junction or ordinary label. Expand the selection only through drawn contacts on the sheet. Keep crossing interiors without a junction separate. A disconnected same-name label stays behind. Use existing connected drag and undo on the resulting group.
- Tools → Annotation → Annotate Schematics previews the numbering order. Across then down sorts by row and Down then across by column, within document order. Each prefix starts at the specified positive number. Preserve assigned names unless resetting duplicates or resetting all unlocked references. One lock protects a whole physical package. The sheet filter chooses packages and all units of an eligible package follow together. Explicit physical overrides reserve names. Close discards the preview. Accept Changes makes one undoable edit. Review PCB consequences through ECO.
- MCP uses existing copy, paste, drag and annotation commands. Optional `numbering` on `eda.schematic_annotate` accepts `start`, `columns_first` and `renumber`. Defaults are 1, false and false.
