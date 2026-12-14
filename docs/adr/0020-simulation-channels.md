# 0020. Per-channel assignments with shared physical terminals

Accepted 2026-12-14. Extends [0019](0019-simulation-assets.md).

A package can contain multiple independent channels and common terminals. Represent each active channel as a reviewed binding to the compiled physical designator. Require distinct terminal sets. When a current probe is requested, reuse a single ideal sensor for every occurrence of that physical pin. This preserves total current and avoids loops of parallel voltage sources. Unused channels stay outside the experiment.

Use the same constrained model compiler for generic templates and supplier files. Expand only bounded, local definitions and rewrite all identifiers. Generic templates persist as independent source snapshots. This keeps historical experiments reproducible and separates illustrative behavior from vendor claims. Source and signal measurements remain in the setup. A numerical reference used to simulate a floating domain leaves the actual schematic and PCB unchanged.
