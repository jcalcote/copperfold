# 0198 · Bind assembly choices to physical occurrences and shared options

2026-12-27 · [M5](../specs/016-m05.md) · [Review](../verification/016-m05.md)

## Context

Two channel instances can refer to the same schematic LED. The assembly list, fitted state and purchase orders must still distinguish D1 from D2. A new first instance can even reuse the logical package ID of an older instance. Renaming a designator must never transfer an approval to a different device.

## Decision

Address a physical package by its stable identity and retain the instance chain for assignments. Keep human-readable references for diagnosis. Explicitly enumerate members of groups derived from a document, a sheet symbol or a class. Snapshot that set and check membership before relying on it. Store options once in the project and subscribe variants by identity. Project shared fields onto the effective population for existing consumers. Separate direct overrides again when editing or serializing. Allow disjoint fields, reject competing writers and support detaching options.

An alternate selects a reviewed manufacturer part for the effective design. Supplier and order code come from that choice's current offers. Assembly options retain the physical package. Changing the underlying CAD model requires separate work under DC-518.

## Consequences

Published data must reject unresolved assignments. A replacement with the old label requires explicit review. Shared edits affect each subscribing population. Users can copy an option to let a variant diverge. The editor's current population and the saved output assignment remain independent.

Older direct overrides can lack a stored occurrence chain. The saved hierarchy at first open is the reference available to Copperfold. Preserve that binding before allowing later hierarchy edits to reach disk. A partial schematic save must not let a legacy assignment in the on-disk manifest adopt a new channel. If the two documents cannot safely be separated, explain how to save them together. This cannot reconstruct a chain that disappeared before the upgrade.
