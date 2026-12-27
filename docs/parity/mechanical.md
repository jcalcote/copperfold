# Mechanical integration

[Parity inventory](README.md) · [Roadmap](../plans/road-to-1.0.md) · [Reference policy](../specs/reference-provenance.md)

**MEC · Baseline review 2026-12-18. Scope limited to the tasks below.** Original review window — 0.15.0.

[0.15 project and assembly audit](../verification/015-project-mechanical-audit.md) · [Controls and limits](../verification/015-m01.md) · 2026-12-27. Existing status retained.

## Starting points

- Copperfold specifications — [mechanical](../specs/mechanical.md) · [component authoring](../specs/component-authoring.md) · [parametric packaging](../specs/parametric-packaging.md)
- [Workflow matrix](../specs/workflow-matrix.md) — 3D bodies

[0.10.0 audit](../verification/0.10.0-audit.md) · [0.14.0 chapter comparison and follow-up schedule](../verification/0.14.0-audit.md) · 2026-12-26.

[M11 fit checks](../verification/015-m11.md) · [MEC-001–004 interactions](../specs/workflow-matrix.md#2026-12-27--0150-m11--mec-001004) · 2026-12-27. Free and linked bodies, scoped clearance and explicit STEP omissions. DC-512/513 track broader placement and rule controls.

## Tasks

| ID and user task | Altium source and date | Required for 1.0 | Status | Counterpart | Design evidence | Interaction evidence | Gap, next release or deferral reason |
| --- | --- | --- | --- | --- | --- | --- | --- |
| MEC-001 Attach and align a STEP body | [AD](https://www.altium.com/documentation/altium-designer/pcb/3d-bodies) 2026-12-18 | Yes | Verified | Native | [Tests](../../crates/eda-engine/tests/mechanical.rs) · [W02](../verification/retro-w02-bodies.md) | [Matrix](../specs/workflow-matrix.md#mechanical-inspection-and-step--2026-12-14--linux) [T08](../verification/retro-t08-mechanical.md) | Power IO vertex alignment and pad snapping. Face constraints excluded. |
| MEC-002 Inspect a populated board from either face | [AD](https://www.altium.com/documentation/altium-designer/pcb/3d-view) 2026-12-18 | Yes | Verified | Native | [Tests](../../crates/eda-engine/tests/mechanical.rs) | [Matrix](../specs/workflow-matrix.md#standard-3d-angles-and-projection--2026-12-14--linux-x11) [T08](../verification/retro-t08-mechanical.md) [T09](../verification/retro-t09-views.md) | Mode switch, rotation, projection and standard views on Linux. |
| MEC-003 Check enclosure height and body clearances | [AD](https://www.altium.com/documentation/altium-designer/pcb/3d-bodies) 2026-12-18 | Yes | Partial | Native | [Spec](../specs/mechanical.md) · [W02](../verification/retro-w02-bodies.md) | [Matrix](../specs/workflow-matrix.md#mechanical-inspection-and-step--2026-12-14--linux) [T08](../verification/retro-t08-mechanical.md) | Scoped checks include tessellated enclosure geometry. Global screening uses bounds. DC-513 tracks live feedback. |
| MEC-004 Export a fitted assembly for mechanical review | [AD](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/mechanical-data-import-export) 2026-12-18 | Yes | Implemented | Native | [Tests](../../crates/eda-engine/tests/mechanical.rs) · [W02](../verification/retro-w02-bodies.md) | [Matrix](../specs/workflow-matrix.md#mechanical-inspection-and-step--2026-12-14--linux) [T08](../verification/retro-t08-mechanical.md) | Independent STEP readback with 140 solids. Desktop export picker exercised on Linux. |
| MEC-005 Push and pull mechanical changes and accept or reject individual edits | [AD](https://www.altium.com/documentation/altium-codesigner/direct-ecad-mcad-design) 2026-12-20 | No | Deferred | — | [M11 audit](../verification/0.10.0-audit.md) | Unverified | Hosted exchange deferred to post-1.0 collaboration. Local STEP has no return change list. |
