# ADR 0003: Upstream egui/eframe desktop stack

**Date:** 2026-11-28  
**Status:** Accepted direction

## Decision

Use upstream Rust egui/eframe for the cross-platform desktop shell, with wgpu-backed rendering where appropriate. Put docking, panel behavior, canvas gestures, shortcuts, and focus semantics behind project-owned adapters informed by the [Altium UI specification](../specs/ui.md). Do not take a dependency on Artcraft's UI wrapper for the first slice.

## Reason and consequences

The author chose upstream libraries to control the Altium-like experience and avoid coupling the product shell to another ecosystem's interaction conventions. The team must implement and test native window behavior, panel layout, clipboard, high-DPI input, IME, and route-preview interactions on Windows, macOS, and Linux. This decision does not prohibit evaluating a small Artcraft component later through a narrow adapter. [eframe source](https://github.com/emilk/egui/tree/main/crates/eframe)
