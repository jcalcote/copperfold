# ADR 0003: Upstream egui/eframe desktop stack

**Date:** 2026-11-28  
**Status:** Accepted direction

## Decision

Use upstream Rust egui/eframe for the cross-platform desktop shell, with wgpu-backed rendering where appropriate. Put docking, panel behavior, canvas gestures, shortcuts, and focus semantics behind project-owned adapters informed by the [Altium UI specification](../specs/ui.md). Do not take a dependency on Artcraft's UI wrapper for the first slice.

## Reason and consequences

The author chose upstream libraries to control the Altium-like experience and avoid coupling the product shell to another ecosystem's interaction conventions. The team must implement and test native window behavior, panel layout, clipboard, high-DPI input, IME, and route-preview interactions on Windows, macOS, and Linux. This decision does not prohibit evaluating a small Artcraft component later through a narrow adapter. [eframe source](https://github.com/emilk/egui/tree/main/crates/eframe)

## Implementation note, 2026-11-28

The first-slice shell uses egui panels for a named project-document tree, resizable Projects/Properties/Messages areas, a floating Components window, and View/status-bar panel controls. This follows Altium's documented [project tree](https://www.altium.com/documentation/altium-designer/managing-project-documents), [panel access](https://www.altium.com/documentation/altium-designer/working-with-panels), and [component placement](https://www.altium.com/documentation/altium-designer/schematic/searching-placing-components), checked 2026-11-28. General popup/floating panel modes and cross-platform interaction verification remain open under this ADR.

## Addendum, 2026-11-28: local file picker

Use the upstream `rfd` native file dialog for File » Open Project and Output Job folder selection. It supports Windows, macOS, and Linux through platform dialogs or the XDG portal while leaving project ownership in the existing Rust session layer. The picker is an adapter for the documented Altium [Open Project browse path](https://www.altium.com/documentation/altium-designer/opening-projects-documents), checked 2026-11-28. Window parenting and visible picker behavior still require platform checks. [rfd documentation](https://docs.rs/rfd/0.18.0/rfd/)

## Routing feedback, 2026-11-30

The desktop keeps an in-progress route local until commit. It queries engine geometry and applied rules for width, electrical islands and live clearance feedback. This keeps connectivity and measured clearance consistent with DRC while allowing Backspace and Cancel before a command enters shared history. Advisory feedback covers copper clearance and board edges during manual routing. The full check runs on the committed board. [Desktop specification](../specs/ui.md) · [Gate 4 evidence](../verification/gate4-power-io/README.md)

## Paired editors, 2026-12-03

The two panes render the same project snapshot and share the desktop owner, command history and revision checks. Each drawing keeps its own camera. Keyboard commands and Properties follow the focused pane. Cross-probing uses the ECO source identity and footprint pin mapping. A probe can move the peer camera without transferring editing focus. Store dock arrangements and layer presets in personal preferences so opening a saved workspace leaves the design files untouched. [Desktop contract](../specs/ui.md) · [Linux verification](../verification/paired-editors/README.md)
