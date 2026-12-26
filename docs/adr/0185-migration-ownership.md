# 0185. Keep migration separate from project ownership

2026-12-26 · [M10](../specs/013-m10.md) · [Verification](../verification/013-m10.md)

A batch can create several projects before any of them has an owner. Give automation an explicit, host-selected job. Keep its analysis and publication outside the attached project's tool set. Tie publication to the reviewed inputs and choices. Each destination commits independently. After interruption, inspect the completed folders before resuming. Opening a result still goes through normal session ownership and unsaved-work checks.

Production checks on large designs can outlast the transport deadline. Keep the project owner authoritative and allow progress inspection during computation. A one-shot CLI owner exposes identity and status to other clients while reserving execution to its initiating client. Correlate work by project, session, revision and request. A lost reply does not authorize repeating a write.

Large STEP payloads can dwarf the rest of a snapshot. Reuse bytes only when the receiver holds matching content, checking fresh payloads before reuse. Cache loss must allow a full transfer. Native storage stays self-contained and unchanged by the transport optimization.
