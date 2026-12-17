# 0058 · Protect coupled and timed groups during automatic routing

Accepted 2026-12-17

An independently routed pair can leave one lane stranded. Validating one lane of a matched group before its mates also rejects otherwise feasible solutions. On a dense board, an unspecified imported minimum can make the normal width fallback too large to leave a pad.

Stage eligible coupled lanes using the existing signal router. Check a matched group together after bounded tuning. Retain accepted electrical routes as protected obstacles for subsequent search and optimization. Replay a pair through the deterministic coupled generator, require both reviewed proposals to match, and validate the final board. Continue to use the existing project timing, routing and layer rules. A supplied profile defines geometry and reference copper. Copperfold does not infer a stack's impedance from an ohm value.

A named strategy in user preferences stores reusable search parameters. Board identifiers, selection and designer-supplied current ratings stay local to the job. An explicit retry width applies only in the absence of positive minimum and preferred widths. This avoids silently weakening a board rule or reusing another board's power limits.

The tradeoff is less flexibility when later routes need space occupied by electrical groups. Failed attempts remain visible and the user can change the scope, strategy or rules. See [electrical routing and strategy controls](../specs/batch-routing.md#electrical-routing) for the public references and remaining limitations.
