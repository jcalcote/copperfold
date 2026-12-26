# 0183. Retain tuning patterns with their actual routed copper

2026-12-25 · [M8U](../specs/013-m08u.md) · [Verification](../verification/013-m08u.md)

A tuning pattern remains editable after import and reopening. Its individual traces and arcs remain the electrical and fabrication geometry. Reconstructing the pattern by recognizing bends would lose intent and could take ownership of unrelated routes.

Keep the union, its original attachment path, controls, lane identities and source evidence in optional PCB Board/Data record 40 field 27. Absence means no pattern ownership. Older plain tracks stay plain. Check ownership and attachment geometry against member records before accepting an edit. Preserve the original generator settings and coordinates separately from the effective editable settings, including lock state. A sub-grid segment that becomes a point keeps its identity in the source mapping. A skew reference alone never grants permission to edit the other trace.

Selection and reopening preserve the actual copper. Regenerate only on an explicit edit. Removing a pattern restores the attachment path. Exploding it keeps the tuned copper and gives up the editing relationship. Both commands participate in project history. A target that cannot be achieved safely requires an explanation and leaves the board unchanged. Check lengths on the resulting copper, including the leads into a shifted pair.
