# PCB routing handoff after Phase 12

2026-12-17 · Routing feature boundary for 0.5.0. The release can still take schematic work. This boundary makes no claim of complete Altium coverage or production readiness.

## Where to resume

Start with [the workflow matrix](../specs/workflow-matrix.md#w08-55), [routing benchmark](../benchmarks/batch-routing.md), [electrical and placement strategies](../specs/batch-routing.md) and [swap groups](../specs/pcb-signals.md#swap-groups-and-optimization). The shared Rust engine owns these workflows. Desktop and MCP operate on revision-bound snapshots.

- Phases 1–8 cover manual PCB objects, layers, routing edits, physical rules, placement, high-speed groups, timing and pours. Consult the [PCB work programme](pcb-0.5.md) for individual gaps and KiCad import limits.
- Phases 9–10 add preflight, guided routing, batch preview, negotiation, recovery, cleanup, diagnostics and electrical constraints. Original copper is preserved by the batch router. A partial preview can leave real opens.
- Phase 11 adds opt-in placement search, comparison against unchanged geometry, scarce-channel reservations and a bounded refinement. The estimator cannot guarantee a routable solution.
- Phase 12 adds reusable swap permissions and a separate designer-reviewed assignment step. It stops at one approved exchange per revision. Rerun the comparison after each edit. The autorouter does not change pin assignments.

## Regression starting point

Generate a new fixture folder with `cargo run --locked -p eda-engine --example signals_reference -- /tmp/new-signals`. Open crossed.edaproj, assign all four signal pins to the same group on one connector, enable its PCB instance and review the best proposal twice, rerunning after the first edit. The synthetic example deliberately permits this reassignment. Real connector pinouts require independent justification.

The expected sequence is 6, 1, 0 crossings and 176, 164, 160 mm of estimated Manhattan length. Global routing on Top with zero vias then joins four connections with no bends. See `crates/eda-engine/tests/signals.rs`, `tests/multipart.rs` under that crate and `scripts/verify_planning.py`. The latter drives real MCP with a disposable copy. Use the [Phase 11 protocol](../benchmarks/batch-routing.md#placement-comparison) to isolate placement changes. Keep project-specific designs and logs outside this repository.

## Subsequent release priorities

1. **Verify eligibility and feedback on realistic banks.** Add explicit pair membership and polarity independent of PCB pair assignment, complete bus and bank constraints, multi-select group editing, import/export and library revision migration. Test large components, alternate symbol units, repeated channels and inaccessible pads. Detect inconsistent declarations and explain each excluded proposal.
2. **Compare actual routing outcomes.** Combine assignment, placement and route trials on identical copies with the same strategy, limits, layers and protected geometry. Include an unchanged baseline. Rank actual opens and violations before vias, bends and length. Avoid exponential search with a bounded shortlist and a time budget. Show which routes improve or regress. Require explicit approval for logical changes, even if a physical trial scores well.
3. **Handle routed and constrained designs.** Review partial escapes, layer matching, attached copper, pours, timing path remapping, paired serpentine and multi-transition pair escapes. Extend transactional checks across back-annotation and ECO. Do not relax clearance or current requirements to increase completion.
4. **Make agent-assisted review explicit.** Establish device evidence for peripheral mux, voltage banks, boot, debugging, firmware and external connector contracts. Show the affected source pins, pad nets and dependent files before change. Retain separate human approval for schematic, PCB and firmware changes. No automatic pin equivalence inferred from electrical type.
5. **Recheck parity and performance.** Repeat the desktop workflow on Windows and macOS, cover context menus and shortcuts, and independently check outputs. Measure cold and warm runs on larger boards. Track route identity and DRC alongside completion, since equal completion can conceal different opens.

References reviewed 2026-12-17 include [Altium pin, pair and part swapping](https://www.altium.com/documentation/altium-designer/sch-pcb/swapping-pins-pairs-parts), [placement rules](https://www.altium.com/documentation/altium-designer/pcb-placement-rules) and [Situs](https://www.altium.com/documentation/altium-designer/pcb/routing/situs-topological-autorouter). Public documentation only.

## Assignment review follow-up · 2026-12-22

[Requalification](../verification/retro-v16-optimization.md) covers pre-route approval, preserving declared polarity, refusal of contacted targets, planning endpoint transfer and reversal of pending gates. Compare with the Altium FPGA example in the [contract](../specs/retro-v16-optimization.md). Configure compatible functions, enable the device and run the optimizer. Copperfold presents individual proposals. There is no unattended fast pass or iterative prompt. Recompute after each approval. Pin and pair edits update both bindings together. Gate updates remain pending until schematic update or reversal. Track broader goals under DC-245–249.
