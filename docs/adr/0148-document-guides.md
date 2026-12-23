# 0148 · Preview the resulting editor layout

2026-12-22 · [V5](../specs/visual-v5.md) · extends [0147](0147-document-drop.md)

When a drag takes the last document out of a pane, the destination can change size. Previewing half of the rectangle under the pointer can promise a different layout from the one produced on release.

Use explicit directional targets in the current editor and preview the layout after source removal, collapse and insertion. Keep the actual workspace unchanged until a validated release. Preserve ordinary stacking outside directional targets. An incoming tab must never create a split on an arrow the user could not see. Keep tool panels and document panes separate.

The public Altium references establish split and merge operations. Directional document guides follow the interaction pattern in [Santos and Aguiar](https://plopcon.org/proceedings/plop/2006/Connection_to_the_Earth/a25-santos.pdf), sections 6–7. Their appearance and hit regions are local decisions. Existing layout storage and compositor boundaries remain unchanged.
