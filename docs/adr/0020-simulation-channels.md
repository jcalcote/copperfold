# 0020. Per-channel assignments with shared physical terminals

Accepted 2026-12-14. Extends [0019](0019-simulation-assets.md).

A package can contain multiple independent channels and common terminals. Represent each active channel as a reviewed binding to the compiled physical designator. Require distinct terminal sets. When a current probe is requested, reuse a single ideal sensor for every occurrence of that physical pin. This preserves total current and avoids loops of parallel voltage sources. Unused channels stay outside the experiment.

Use the same constrained model compiler for generic templates and supplier files. Expand only bounded, local definitions and rewrite all identifiers. Generic templates persist as independent source snapshots. This keeps historical experiments reproducible and separates illustrative behavior from vendor claims. Source and signal measurements remain in the setup. A numerical reference used to simulate a floating domain leaves the actual schematic and PCB unchanged.

## Section identity and revisions · 2026-12-24

[Contract U1–U5](../specs/012-s04.md). Each reviewed occurrence can identify an individual placed section or a whole physical package. A package wrapper and individual sections cannot drive the same package in one experiment. A common terminal can belong to a separate supply symbol. Excluding a section retains its assignment for reactivation. Keep supplier definitions immutable and resolve local instance values when preparing the deck. Store settings with the experiment to allow different models of one physical part in different studies.

A designator alone cannot attest to physical identity. Track the reviewed part, relevant pin data, source and mapping in new reviews and check current probe targets independently. Old setups cannot reconstruct past identities. Let them run under their original rules with a visible warning. Require explicit review to mix them with scoped assignments on one package. Never update other experiments by searching the filesystem. This complements the original [snapshot decision](0019-simulation-assets.md) and isolates changes to one project's active experiment.
