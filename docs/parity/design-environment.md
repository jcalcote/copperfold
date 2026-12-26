# Design environment

[Parity inventory](README.md) · [Roadmap](../plans/road-to-1.0.md) · [Reference policy](../specs/reference-provenance.md)

**ENV · Baseline review 2026-12-18. Scope limited to the tasks below.** Proposed review window — 0.14.0.

## Starting points

- Copperfold specifications — [design environment](../specs/design-environment.md) · [ui](../specs/ui.md)
- [Portable settings and scope](../specs/014-m02.md) · [W11 DC-001/002](../verification/014-m02.md), 2026-12-26. X11 and native Wayland reset and selective local transfer. Desktop profile changes leave design data untouched. Managed installation migration and native picker interaction unverified.
- [Command resources](../specs/014-m04.md) · [W11 DC-380](../verification/014-m04.md), 2026-12-26. Menu keys, Un-Route and linked commands on Linux. Specialist popups, global search and custom bitmaps DC-478–480.
- [Workflow matrix](../specs/workflow-matrix.md) — W11

[M11 audit](../verification/0.10.0-audit.md) · 2026-12-20 · Current chapter comparison and follow-up schedule.

## Tasks

| ID and user task | Altium source and date | Required for 1.0 | Status | Counterpart | Design evidence | Interaction evidence | Gap, next release or deferral reason |
| --- | --- | --- | --- | --- | --- | --- | --- |
| ENV-001 Arrange and restore docked panels | [AD](https://www.altium.com/documentation/altium-designer/working-with-panels) 2026-12-21 | Yes | Verified | Native | [Tests](../../apps/copperfold/src/desktop/ui/panel_groups.rs) | [Layout exercises](../verification/retro-03-panels.md) | Four edges, tiles, native floats and preset recovery on Linux X11. Physical multi-monitor and other platforms unverified. [Landing feedback](../verification/visual.md#landing-feedback) on Linux, 2026-12-23. [Frame ownership](../verification/visual.md#frame-ownership) verified in both directions. [Tab ownership by display mode](../verification/visual.md#tab-ownership-by-display-mode) exercised 2026-12-23. |
| ENV-002 Change document focus in a split view | [AD](https://www.altium.com/documentation/altium-designer/design-environment) 2026-12-18 | Yes | Verified | Native | [Walkthrough](../verification/paired-editors/README.md) | [Walkthrough](../verification/paired-editors/README.md) | X11 split and detached probing, focus and recovery [exercised](../verification/retro-03-windows.md). [Icon previews and tree navigation](../verification/retro-03-insight.md) exercised separately. [Document return and drag feedback](../verification/document-docking.md) exercised on KWin Wayland and X11, DC-253. Physical displays and other platforms unverified. [Landing feedback](../verification/visual.md#landing-feedback) on Linux, 2026-12-23. |
| ENV-003 Recover from an interrupted editing command | [AD](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) [AD2](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques) 2026-12-18 | Yes | Partial | Native | [Tests](../../crates/eda-engine/tests/route_edit.rs) | [Walkthrough](../verification/paired-editors/README.md) [R03c](../verification/retro-03-navigation.md) [M5](../verification/014-m05.md) | Esc and paused placement exercised. Audit cancellation across modal edits. [Q06](../verification/retro-q06-zoom.md). |
| ENV-004 Customize shortcuts and restore defaults | [AD](https://www.altium.com/documentation/altium-designer/shortcut-keys) 2026-12-26 | Yes | Verified | Native | [Tables](../../apps/copperfold/src/desktop/ui/shortcuts.rs) | [M3](../verification/014-m03.md) | Eight schematic and seven PCB actions. Linux X11 and Wayland. DC-476 and DC-477 cover other commands and interactive keys. Other platforms unverified. |
| ENV-005 Cross-probe a schematic pin and PCB pad | [AD](https://www.altium.com/documentation/altium-designer/sch-pcb/cross-probing-selecting) 2026-12-18 | Yes | Verified | Native | [Walkthrough](../verification/paired-editors/README.md) | [Walkthrough](../verification/paired-editors/README.md) [R03d](../verification/retro-03-selection.md) | J3 and split probes exercised. Broader channel interactions remain unverified. |
| ENV-006 Find similar objects and edit a selection | [AD](https://www.altium.com/documentation/altium-designer/find-similar-objects-tools) 2026-12-18 | Yes | Partial | Native | [Desktop](../../apps/copperfold/src/desktop/ui/similar.rs) | [Walkthrough](../verification/power-io-test/README.md) [R03d](../verification/retro-03-selection.md) | Mixed values and narrowed groups exercised. Spreadsheet editing tracked in DC-032. |
| ENV-007 Filter a design with a saved expression | [AD](https://www.altium.com/documentation/altium-designer/design-object-selection) 2026-12-18 | Yes | Partial | Native | [Tests](../../crates/eda-engine/tests/filter.rs) | [Walkthrough](../verification/power-io-test/README.md) [R03d](../verification/retro-03-selection.md) | CSV IDs, favorites and pagination checked. Additional functions tracked in DC-035. |
| ENV-008 Install and start a local project after an upgrade | [AD](https://www.altium.com/documentation/altium-designer/installation-management) 2026-12-20 | Yes | Partial | Alternative | [Linux checks](../verification/0.10.0-m11.md) | [Linux checks](../verification/0.10.0-m11.md) | Portable extraction and Recent Projects. Test clean installs and upgrades on all three platforms in 0.15.0. |
