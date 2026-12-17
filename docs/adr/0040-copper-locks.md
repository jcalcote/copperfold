# 0040. Preserve locked copper across edit paths

Accepted 2026-12-16.

A designer can finish a critical route before the surrounding board is ready. Make a geometry lock part of the track or via, shared by the desktop and automation. Store it as an optional true flag in the PCB document. Older records remain editable. The granularity is one persisted object, including all segments of a track.

Exclude locked objects from displacement candidates and automatic removal. Compare locked geometry and identity before accepting a tentative board change. This also covers indirect edits through other objects and protects a multi-object transaction from partial success. Continue to allow ECO net reassignment and non-geometric metadata changes. The lock is a design aid and does not grant or restrict access to project files.

Keep direct selection for inspection. Confirm an unlock separately from the next move so the design can be inspected or relocked without an unintended drag. See the [interaction and reference](../specs/pcb-routing.md#lock-routed-copper).

2026-12-16 amendment. [Board, net, component and single-connection un-routing](../specs/pcb-routing.md#clean-and-un-route-nets) may include locked objects only on explicit request for the current revision. The command removes those objects atomically. Undo restores their locks. Cleaning exact duplicates never requires an override and always preserves the locked copies.
