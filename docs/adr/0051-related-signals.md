# 0051 · Separate differential intent from routed copper

Accepted 2026-12-17. Extends [0047](0047-routing-policy.md) and [0049](0049-local-routing-edits.md).

Store optional sheet directives in Main field 22. Reference drawing identities so renames preserve the assignment. Resolve each channel through its own pin and pad map during ECO. Store PCB pairs and ordered geometry rules in Board/Data field 13. A PCB pair owns two net identities. Names and suffixes help users make assignments. A suffix alone never authorizes pairing or a polarity change.

Keep runs as ordinary tracks and vias, with one revision check and one undo transaction for a group. This permits independent manual edits and ordinary CAM. It also means that moving one track can violate intent. Recompute measurements from the current geometry and surface violations in DRC. Restrict replacement to complete simple routes and require explicit review before exchanging pad bindings.

[Sources, scopes and limitations](../specs/pcb-signals.md) reviewed 2026-12-17. Delay, electrical phase and topology-aware timing require further models.
