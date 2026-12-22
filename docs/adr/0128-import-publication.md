# 0128 · Publish the reviewed KiCad project before opening it

2026-12-22 · [Q01](../specs/retro-q01-wizard.md)

The designer reviews a conversion in memory. Reading the source again during publication can substitute different inputs after approval. Writing straight into the destination can leave a partial folder blocking retry. Opening a project is a separate operation and may fail even after a successful save.

Publish the reviewed snapshot through the exclusive new-project staging path. Include the conversion report in that publication. A successful import remains on disk when activation is cancelled or fails. Keep ownership checks through activation, so replacement files cannot be opened as the reviewed import. Changing the source requires going Back and analyzing again.

The report records an import event and does not participate in design connectivity, validation or undo. Rechecking a modified design requires current ERC, ECO and DRC. This decision covers whole project and schematic-only conversions. Pours and masks over an existing design have separate acceptance checks.
