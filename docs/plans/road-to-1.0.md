# Copperfold roadmap to 1.0

Copperfold is a developer preview. See the [release history](https://jcalcote.github.io/copperfold/releases/) for shipped features. The [progress dashboard](https://jcalcote.github.io/copperfold/progress/) tracks work on the development branch, including workflows that still need verification.

The [finding roadmap](finding-roadmap.md) groups open retrospective findings into testable milestones. The [0.15.0 reliability plan](0.15.0.md) links each milestone to its specification, review and acceptance evidence.

## Permanent release criterion for 1.0

Accepted in [ADR 0068](../adr/0068-permanent-release-criterion.md).

An experienced Altium Designer user should be able to undertake a conventional professional single-board electronics project in Copperfold, from initial schematic capture through manufacturing release and subsequent engineering revisions, without encountering a missing fundamental capability, requiring extensive retraining or depending on another EDA application to complete the work.

Target broad Altium coverage and a familiar experience. Follow the [permanent design principle](../adr/0067-independent-component-infrastructure.md) when a proprietary service needs an independent counterpart. A user should still recognize the engineering objects, commands, feedback and recovery steps.

Version numbers describe successive releases. After 0.9.0 comes 0.10.0. Insert or reorder development releases as evidence warrants. Use the proposed checks below to gather evidence for the permanent criterion.

## Engineering priorities

The [0.11.0 review](0.11.0.md) covered connected editing and project windows. [0.12.0](0.12.0.md) added simulation exercises with measured results. The [0.13.0 verification](../verification/013-m12.md) follows KiCad designs through conversion, independent reopen and comparison with source data. The CM5 IO Board matched all 160 multi-pad groups. Imported exclusions still need review. Native Altium exchange and KiCad write-back remain open. See the [format assessment](../verification/013-format-feasibility.md).

The [0.14.0 audit](../verification/0.14.0-audit.md) records Linux shortcut, navigation, bulk edit and upgrade exercises. See [preview qualification](../verification/014-m15.md) for package and platform checks. The release verification key is provisioned. See the 0.15.0 update exercise below. Confirm file chooser ownership and physical input timing on actual desktops.

The [0.15.0 qualification](../verification/015-m13.md) brings together [large project measurements](../verification/015-m03.md), [interruption recovery](../verification/015-m06.md) and [edited older projects](../verification/015-m07.md). Linux checks also cover 64-layer output, hatch connections, enclosure clearance, a simulated print queue and local update recovery. [Publication checks](../verification/015-m13.md#publication-follow-up--2026-12-27) cover native CI and public Linux upgrades. Physical printing and end-user Windows and macOS upgrades remain open.

The [0.16.0 revision plan](0.16.0.md) follows repeated sheets through print, component and drawing edits, constraint transfer, validation, report templates, CAM and local collaboration. Compare the [local release checks](../verification/016-m12.md) with [converted boards](../verification/016-m13.md) and [preview qualification](../verification/016-m14.md). Repeat the [comprehensive review](../parity/README.md#reports-and-recurring-reviews) in 0.17.0 or 0.18.0.

## Development releases

| Release | Focus | Representative exit check |
| --- | --- | --- |
| 0.6.0 | Component engineering and lifecycle management | Compare library revisions, replace a part and review the PCB changes. See the [P11 review](../verification/0.6.0-p11.md). |
| 0.7.0 | ERC, DRC and constraint management | Reconcile the [rule inventory](../specs/rule-coverage.md). Test scoped rules, priorities, exceptions, known violations and clean controls across interactive and batch checks. |
| 0.8.0 | Schematic editing and design reuse | Reuse and revise hierarchical circuitry, buses and repeated channels while preserving connectivity and annotation. |
| 0.9.0 | Professional documentation, printing and Draftsman | Regenerate schematic PDFs and dimensioned assembly and fabrication drawings after a board revision. |
| 0.10.0 | Manufacturing outputs and fabrication interchange | Reproduce variant-specific jobs and verify exported geometry, drill data, netlists and assembly data independently. |
| 0.11.0 | PCB editing and interactive routing | Revise placed and routed dense multilayer designs under constraints. Exercise [routing follow-ups](routing-after-0.5.md), recovery and undo. |
| 0.12.0 | Simulation and circuit analysis | Bind representative device models, diagnose unsupported inputs and compare results against known circuits. |
| 0.13.0 | KiCad migration and format assessment | Compare connectivity and geometry, report losses and reopen independently of the source. Assess other formats under the [reference boundary](../specs/reference-provenance.md). |
| 0.14.0 | Desktop familiarity, customization and productivity | Exercise routine work using documented menus, shortcuts, panels, mouse gestures and cancellation on each supported OS. |
| 0.15.0 | Scale, reliability and recovery | Measure large projects, long sessions, undo and save performance. Test interrupted saves and recovery on all supported platforms. |
| 0.16.0 | Revise a manufactured single board | Follow a saved revision through validation, variant outputs and a reproducible local release. Check where converted boards differ or block release. |
| 0.17.0 onward | Real-world qualification and remaining gaps | Repeat professional design journeys, resolve blockers and rerun affected acceptance checks. Add releases as needed. |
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
