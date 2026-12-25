# 0181 · Keep source manufacturing choices separate from effective output

2026-12-25 · [M8Q](../specs/013-m08q.md) · [Evidence](../verification/013-m08q.md)

A plot configuration can describe a drawing, a partial set of layers or a complete fabrication job. A board's last output format does not describe every other output. KiCad 10.0.6 [stores a numeric format](https://github.com/KiCad/kicad-source-mirror/blob/10.0.6/pcbnew/pcb_plot_params.cpp#L202) from the [plot format enumeration](https://github.com/KiCad/kicad-source-mirror/blob/10.0.6/include/plotters/plotter.h#L63). Gerber is 1. PDF and SVG are 4 and 5 respectively. The two CM5 controls exercise the latter formats.

Retain source manufacturing metadata in the native project. Preserve each explicit reference separately from its activation and the PCB working grid. Use a matched reference for Gerber and NC output within one job. Keep direct settings independent. Never use an imported folder as a destination. Require resolution before emitting files where the active preset cannot be represented safely. Acknowledging a native substitute must not bypass mandatory copper or safety checks.

Placement eligibility, purchasing and fitting answer different questions. Preserve existing board exclusions independently of schematic intent. Reconcile through explicit ECO. A numbered physical pad can define an assembly coordinate even when the schematic part has no electrical terminals. Preserve actual plated material and hole geometry and expose conflicts instead of inferring a signal.
