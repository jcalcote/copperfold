# 0146 · Keep earlier and current stock terminal artwork together

Accepted 2026-12-22 · [V18](../specs/retro-v18-terminals.md)

The stock TRIAC, optocoupler and tri-state buffer changed their drawings or terminal positions. Overwriting a saved library entry could detach existing wires. Reusing it for new generic placements could silently give the designer an obsolete drawing.

Choose the saved definition by component identity when editing. For a new generic placement beside recognized former stock, use a deterministic separate current symbol identity. Retain that identity for subsequent placements. Reuse a compatible package and its STEP override independently of the schematic drawing. Check terminal identity and generated land geometry before accepting reuse.

This can leave two library entries for one family. Existing instances retain their saved geometry and wires. Projects created with current stock alone continue to use the original identity. The change needs no format migration.
