# 0052 · Measure explicit paths and tune ordinary tracks

Accepted 2026-12-17. Extends [0051](0051-related-signals.md).

Persist optional timing intent in Board/Data field 14. Use ordered pad identities for each xSignal leg and permit explicit jumps between pads of a series device. Reconstruct the centerline path from the current board. Never choose a shortest route through a loop to silently resolve ambiguity. Keep total routed length available independently of endpoint length.

Profiles carry external fabrication geometry and propagation data. Missing rates yield unknown delay. Controlled impedance checks compare layout settings and geometry to supplied targets. Solver-based impedance and waveform simulation need independent validation. No material constant is inferred from a stack material name.

Apply an accordion to existing track vertices in one undoable desktop or MCP edit. The result remains directly editable in the normal routing tools. This sacrifices later parametric retuning in exchange for consistent clearances, identity, manufacturing and undo. See [assumptions and sources](../specs/pcb-timing.md).
