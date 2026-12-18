# Copperfold roadmap to 1.0

Proposed sequence · 2026-12-18 · Starting point [0.6.0 P10](../specs/component-management.md#p10--cross-project-acceptance)

## Permanent release criterion for 1.0

Accepted in [ADR 0068](../adr/0068-permanent-release-criterion.md).

An experienced Altium Designer user should be able to undertake a conventional professional single-board electronics project in Copperfold, from initial schematic capture through manufacturing release and subsequent engineering revisions, without encountering a missing fundamental capability, requiring extensive retraining or depending on another EDA application to complete the work.

Target broad Altium coverage and a familiar experience. Follow the [permanent design principle](../adr/0067-independent-component-infrastructure.md) when a proprietary service needs an independent counterpart. A user should still recognize the engineering objects, commands, feedback and recovery steps.

Version numbers describe successive releases. After 0.9.0 comes 0.10.0. Insert or reorder development releases as evidence warrants. Use the proposed checks below to gather evidence for the permanent criterion.

## Next steps, in order

1. **Inventory before P11.** [Initial pass recorded](../verification/parity-baseline/README.md) on 2026-12-18. Continue the chapter review at each [audit](../parity/README.md#reports-and-recurring-reviews). Map the [public Altium Designer documentation](https://www.altium.com/documentation/altium-designer) (overview reviewed 2026-12-18) to the [parity inventory](../parity/README.md). Establish the required 1.0 workflows, identify omissions and record unknowns. Reconcile the results with the provisional release sequence below. The existing [workflow matrix](../specs/workflow-matrix.md) remains the record of observed interactions and results.
2. **Complete 0.6.0 P11.** Follow [Altium’s Update From Libraries workflow](https://www.altium.com/documentation/altium-designer/schematic/updating-components-database-file-based-libraries) (reviewed 2026-12-18). Verify each detailed interaction against its reference before implementation.
3. **Audit 0.6.0 usability and release readiness.** Repeat acquisition, placement, sourcing, update and replacement on disposable projects. Verify old projects, offline reopen, packaged examples and supported platforms. Record unresolved issues and release decisions separately.

### P11 · Update From Libraries and replacement

Implemented for local generic revisions and mapped project symbols on 2026-12-18. [Acceptance evidence and remaining differences](../specs/workflow-matrix.md#p11). Feature scope frozen for local 0.6.0 qualification.

| Step | Intended result |
| --- | --- |
| P11A | Scan project-wide library links and revisions. Distinguish current, changed, missing and locally edited components. |
| P11B | Compare symbol, footprint, parameters and model changes side by side. Surface affected instances and uncertainties. |
| P11C | Review and selectively apply changes across instances and sheets. Preserve excluded instances and intentional overrides. |
| P11D | Replace a component with explicit pin mapping. Identify incompatible or unresolved connections before committing. |
| P11E | Review the PCB ECO and ActiveBOM consequences. Exercise undo, save/reopen and equivalent MCP operations. |

Acceptance example: correct a relay footprint used on repeated sheets, keep one instance unchanged, then review a replacement for an obsolete relay. Compare pin-to-net identity, retained routing, affected pads and purchasing approvals before and after the ECO. Exercise cancellation and undo. Use a project-owned fixture or authorized disposable copy.

## Development releases

| Release | Focus | Representative exit check |
| --- | --- | --- |
| 0.6.0 | Component engineering and lifecycle management | Complete the P11 revision and replacement journey above. |
| 0.7.0 | ERC, DRC and constraint management | Reconcile the [rule inventory](../specs/rule-coverage.md). Test scoped rules, priorities, exceptions, known violations and clean controls across interactive and batch checks. |
| 0.8.0 | Schematic editing and design reuse | Reuse and revise hierarchical circuitry, buses and repeated channels while preserving connectivity and annotation. |
| 0.9.0 | Professional documentation, printing and Draftsman | Regenerate schematic PDFs and dimensioned assembly and fabrication drawings after a board revision. |
| 0.10.0 | Manufacturing outputs and fabrication interchange | Reproduce variant-specific jobs and verify exported geometry, drill data, netlists and assembly data independently. |
| 0.11.0 | PCB editing and interactive routing | Revise placed and routed dense multilayer designs under constraints. Exercise [routing follow-ups](routing-after-0.5.md), recovery and undo. |
| 0.12.0 | Simulation and circuit analysis | Bind representative device models, diagnose unsupported inputs and compare results against known circuits. |
| 0.13.0 | Altium and third-party migration | Evaluate permitted formats under the [reference boundary](../specs/reference-provenance.md). Compare connectivity and geometry, report losses and reopen independently of the source. |
| 0.14.0 | Desktop familiarity, customization and productivity | Exercise routine work using documented menus, shortcuts, panels, mouse gestures and cancellation on each supported OS. |
| 0.15.0 | Scale, reliability and recovery | Measure large projects, long sessions, undo and save performance. Test interrupted saves and recovery on all supported platforms. |
| 0.16.0 onward | Real-world qualification and remaining gaps | Repeat professional design journeys, resolve blockers and rerun affected acceptance checks. Add releases as needed. |
| 1.0.0 | General-purpose production release | Meet the release criteria below. |

Every release includes regression fixes, desktop interaction checks, relevant MCP coverage and updated evidence. Address defects when found even if the broader area has a later release assigned.

## Proposed 1.0 acceptance criteria

- Every required inventory entry has verified design results and desktop interactions. Record any independent substitute and demonstrate that it completes the same task.
- Qualify complete journeys on representative real designs, including a repeated-channel board and a dense multilayer board. Cover creation, a late engineering change, manufacturing handoff and a subsequent revision. Record feedback from experienced Altium users under the reference-use policy.
- Verify rule enforcement with positive and negative cases. Independently inspect manufacturing output against design intent. Resolve known blockers involving data loss, unintended connectivity changes, misleading validation or incorrect fabrication data.
- Record Windows, macOS and Linux evidence for installation, editing, project compatibility, performance and recovery. Identify remaining platform-specific limitations.
- Review unresolved defects, unverified paths and deferrals explicitly. A required workflow that needs another EDA tool remains a blocker.

## Specialist scope that may follow 1.0

Rigid-flex, harness design, multi-board assemblies, FPGA development, advanced electromagnetic, signal-integrity and power-integrity simulation, enterprise PLM, hosted workspaces, real-time collaborative editing and commercial-grade autorouter optimization may follow 1.0. Preserve extension points. These exclusions do not excuse gaps in everyday manual routing, electrical checks, local revision management or ordinary single-board manufacturing.
