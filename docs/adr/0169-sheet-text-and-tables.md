# 0169. Retain editable text and table structure on the sheet

2026-12-25 · [M8K4](../specs/013-m08k4.md) · [Comparison](../verification/013-m08k4.md)

Preserve authored content separately from the text shown on the page. A repeated sheet can display different values in different occurrences. A cell reference can change after another cell is edited. Resolve these from the native project, with bounded traversal and visible diagnostics. Never run simulation commands or open a hyperlink as a side effect of rendering.

A frame has layout and independent lettering orientation. Keep imported angles, margins, overflow behavior and styling while applying the documented native transform behavior to later edits. Preserve tables as a grid with owners for merged cells and shared borders. Use the same content and geometry for selection, editing, desktop and publication. Keep unsupported values available for repair.

General schematic tables are a Copperfold extension for migration. The editable grid requires more structure and validation than a group of lines and captions. It allows subsequent revisions without reconstructing the source manually.
