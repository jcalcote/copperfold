# Advanced systems

[Parity inventory](README.md) · [Roadmap](../plans/road-to-1.0.md) · [Reference policy](../specs/reference-provenance.md)

**ADV · Baseline review 2026-12-18. Scope limited to the tasks below.** Original review window — Specialist scope review.

## Starting points

- Copperfold specifications — [mechanical](../specs/mechanical.md) · [pcb signals](../specs/pcb-signals.md) · [pcb timing](../specs/pcb-timing.md) · [layer stack](../specs/layer-stack.md)
- [Workflow matrix](../specs/workflow-matrix.md) — PCB phases 6–8 for related single-board work
- Review proposed specialist deferrals individually. Geometric routing checks alone cannot qualify electrical simulation.

[0.10.0 audit](../verification/0.10.0-audit.md) · [0.14.0 chapter comparison and follow-up schedule](../verification/0.14.0-audit.md) · 2026-12-26.

## Tasks

| ID and user task | Altium source and date | Required for 1.0 | Status | Counterpart | Design evidence | Interaction evidence | Gap, next release or deferral reason |
| --- | --- | --- | --- | --- | --- | --- | --- |
| ADV-001 Define a rigid-flex stack and bend | [AD](https://www.altium.com/documentation/altium-designer/pcb/rigid-flex-design) 2026-12-18 | No | Deferred | — | [Spec](../specs/layer-stack.md) | Unverified | Specialist flex regions and bend modeling deferred. |
| ADV-002 Check inter-board connections in an assembly | [AD](https://www.altium.com/documentation/altium-designer/multi-board-design/physical-assembly) 2026-12-18 | No | Deferred | — | [Spec](../specs/mechanical.md) | Unverified | Single-board assembly export remains in scope. Multi-board mating deferred. |
| ADV-003 Document a wiring harness | [AD](https://www.altium.com/documentation/altium-designer/harness-design) 2026-12-18 | No | Deferred | — | [Spec](../specs/schematic-buses.md) | Unverified | Physical cable documentation deferred independently of schematic signal harnesses. |
| ADV-004 Analyze signal integrity beyond geometric checks | [AD](https://www.altium.com/documentation/altium-designer/analyzing-pcb/si-analysis/si-analyzer-altium) 2026-12-18 | No | Deferred | — | [Spec](../specs/pcb-timing.md) | Unverified | Geometric limits and delay estimates remain in scope. Waveform integrity analysis deferred. |
| ADV-005 Analyze power distribution | [AD](https://www.altium.com/documentation/altium-designer/power-analyzer) 2026-12-18 | No | Deferred | — | [Spec](../specs/simulation.md) | Unverified | DC circuit simulation does not qualify a PCB power distribution solver. Specialist analysis deferred. |
| ADV-006 Integrate programmable device design | [AD](https://www.altium.com/documentation/altium-designer/working-with-fpga-pin-mapper) 2026-12-18 | No | Deferred | — | [Spec](../specs/pcb-signals.md) | Unverified | Programmable device vendor integration deferred. Review ordinary pin swapping under LAY-016. |
| ADV-007 Exchange simulation studies with Ansys CoDesigner | [AD](https://www.altium.com/documentation/altium-designer/analyzing-pcb/ansys-codesigner) 2026-12-20 | No | Deferred | — | [M11 audit](../verification/0.10.0-audit.md) | Unverified | Post-1.0 specialist analysis review. No linked field solver studies. |
