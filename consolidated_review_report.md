# Consolidated Goldfish Review — Altium-oriented EDA application

**Target:** [design](docs/designs/altium-eda-application.md), 294 lines  
**Baseline:** [accepted concept brief](concepts_brief.md)  
**Review mode:** Uninterrupted EGM stages 5–9. All required fresh-context reviewers completed. External linked pages were excluded from the reviewers' reading lists; source claims in the design were not independently verified in this review. The review itself did not edit the design. A subsequent clarification assigned fixture design to the implementation team and added the test points to the planned board; stage reports remain snapshots of the earlier text.

## Result

The design communicates a coherent direction: a Rust Altium Designer clone, one end-to-end power and I/O board slice, and a shared engine for desktop, CLI, and MCP. Altium defines the product workflow; the project documents and implements that reference for each supported slice. It is **ready for specification work, not yet ready for production implementation** under EGM's zero-decision implementation standard. The four core implementation contracts are assigned to future repository specifications but do not yet exist. The review found no new high-level contradiction in Stage 8.

The highest-value next step is for the implementation team to extract the supported workflow from Altium evidence and write the first-slice normative specifications already listed in the plan, then make implementation phases depend on those contracts. These are engineering deliverables, not design homework for the author. User input is needed only for choices Altium cannot answer or for a deliberate departure from its behavior. The findings below do not require putting every byte layout and rule predicate into this design overview or producing a flawless physical board before software work starts.

## Prioritized action items

### 🔴 Blockers before production implementation

**B1. Create a reference-board acceptance contract.** The implementation team, using agent assistance, drafts `docs/specs/reference-board.md` and its fixture. It chooses documented components, checks voltage, current, pinouts, recommended external parts, and footprints against datasheets, and records the exact symbol and footprint IDs, pin-to-pad and net maps, test points, board outline, stack, rules, seeded failures, and expected fabrication files. The design now includes the test points promised in CUJ 1; the fixture specification must carry them through. Make one modest board reproducible across desktop, CLI, and MCP tests, and use separate small fixtures for edge cases. The user is **not** expected to hand-design or certify a board. This is a software acceptance fixture, with no claim that its outputs constitute a production-ready PCB. **Evidence:** [Stage 6](comprehension_report.md), [Stage 7](critic_report.md), [Stage 9](implementation_readiness_report.md).

**B2. Specify the native format before writing a parser or writer.** Complete `docs/specs/native-files.md`: manifest keys and encoding, CFB stream paths, record framing and fields, units and IDs, released version handling, unknown-field preservation or named failure, text export, and golden round trips. The first release needs deterministic bytes and rejection behavior; “when possible” cannot decide whether data may be lost. **Evidence:** [Stage 9](implementation_readiness_report.md), finding 2.

**B3. Specify commands, revisions, ECOs, validation, and undo.** Complete `docs/specs/commands.md` and `docs/specs/eco.md` with first-slice query and mutation schemas, result/error types, project and document revision relationships, command ordering, transaction/undo scope across clients, stale-command behavior, ECO selection and preservation rules, and which findings block commit versus report a design still in progress. Test a temporarily unrouted board, partial ECO, concurrent edit, and stale ECO. **Evidence:** [Stage 6](comprehension_report.md), findings 1, 2, 4; [Stage 7](critic_report.md), finding 3; [Stage 9](implementation_readiness_report.md), finding 3.

**B4. Specify checks and fabrication outputs with exact expected results.** Complete `docs/specs/rules.md` and `docs/specs/outputs.md` with rule predicates, geometry and exclusions, severities, Gerber and NC Drill units and precision, names, output-job syntax, revision/hash manifest, and expected files and findings for the reference board. **Evidence:** [Stage 9](implementation_readiness_report.md), finding 4.

**B5. Add a concise risks and mitigations section to the feature specification.** Cover local client access, stale or competing edits, interrupted saves, corrupt/unsupported native records, and performance of the supported first-board journey. For each, state detection, response, and remaining limit. This is a structural requirement of the installed EGM feature-spec standard, not a call for a broad remote security system. **Evidence:** [Stage 7](critic_report.md), finding 1; [Stage 8](intermediate_zoom_out_report.md), finding 4.

### 🟡 Major work before the affected implementation phase

**M1. Finish the local session contract.** In `docs/specs/session.md` and `docs/specs/mcp.md`, define the same-user endpoint and discovery, OS lock behavior and startup races, attach/launch/close transitions, local client identity check, first-slice MCP names and schemas, revision broadcasts, and long-operation cancellation. State the first slice has no remote listener. Project roles and remote permissions are outside this local-only scope. **Evidence:** [Stage 7](critic_report.md), findings 2–3; [Stage 8](intermediate_zoom_out_report.md), finding 4; [Stage 9](implementation_readiness_report.md), finding 5.

**M2. Make per-document recovery diagnosable.** Keep the accepted sequential Save All behavior. Define document lineage or saved-source references so the loader can distinguish an intentionally saved schematic awaiting ECO from an interrupted or incompatible set. Specify each temp/write/flush/archive/replace boundary, history naming and retention, and what a user can restore when a coherent set exists. State plainly when no such set is guaranteed. **Evidence:** [Stage 5](zoom_out_report.md), finding 2; [Stage 6](comprehension_report.md), finding 1; [Stage 7](critic_report.md), finding 4; [Stage 9](implementation_readiness_report.md), finding 7.

**M3. Specify observable desktop interactions from Altium evidence.** In `docs/specs/ui.md`, record Altium's focus, selection, drag and route preview/commit/cancel, shortcut, dialog, and panel behavior for the supported journey; implement that reference through the chosen desktop stack. Pin the panel implementation approach after the planned prototype and give Windows, macOS, and Linux smoke checks observable pass criteria. Deferred polish for agent activity can remain open after the command-state guarantees in B3 and M1 are fixed. **Evidence:** [Stage 9](implementation_readiness_report.md), findings 6 and 11.

**M4. Make the build sequence incremental.** Give each of the seven steps a buildable deliverable and a test gate. Select dependency versions and adapters before their respective implementation phases, while keeping the existing file inventory provisional until the contracts are approved. The report found no issue with source files being absent today. **Evidence:** [Stage 8](intermediate_zoom_out_report.md), finding 5; [Stage 9](implementation_readiness_report.md), findings 8–9.

**M5. Clarify performance and release language.** Preserve the author's 500,000-object, five-second durable-save target and record the benchmark machine and method already proposed. Say whether missing five seconds blocks the first release or triggers measured remediation with an explicit release decision. Define minimal responsiveness and smoke-test thresholds for the first-board workflow; do not add speculative indexing or remote backpressure mechanisms without a measured need. **Evidence:** [Stage 5](zoom_out_report.md), finding 3; [Stage 7](critic_report.md), finding 7; [Stage 8](intermediate_zoom_out_report.md), finding 3; [Stage 9](implementation_readiness_report.md), findings 10–11.

**M6. Record why the chosen native format is Altium-shaped.** The accepted direction uses an independently defined CFB format with Altium-like organization. Add a short ADR comparison with a simpler versioned native encoding, explaining the concrete benefit and costs for the first slice. This records the choice; it does not silently replace CFB or pull import/export into the first slice. **Evidence:** [Stage 5](zoom_out_report.md), finding 1; [Stage 7](critic_report.md), finding 5; [Stage 8](intermediate_zoom_out_report.md), finding 1.

### 🟢 Editorial and scope cleanup

**N1. Remove unsupported attribution and repetition.** In Alternatives, state the decision and trade-off without repeated “Rejected by author” unless linked to a decision record. Remove the repeated Open Questions sentence and irrelevant citation. Consolidate repeated observation and file-exchange caveats, expand EDA/ECO/ERC/DRC/CFB once, and clarify the three-pin fixture wording. **Evidence:** [Stage 6](comprehension_report.md), finding 5; [Stage 7](critic_report.md), findings 8–12; [Stage 9](implementation_readiness_report.md), finding 12.

**N2. Keep future-proofing tests tied to explicit invariants.** The high-pin and parent-context tests can stay if they verify the stable-identity contract, but avoid implying that they validate future hierarchy workflows. Tighten the wording and use “verify” rather than “prove” for finite fixtures. **Evidence:** [Stage 5](zoom_out_report.md), finding 4; [Stage 7](critic_report.md), finding 10; [Stage 9](implementation_readiness_report.md), finding 13.

## Decision challenges, not automatic reversals

Three independent zoom-out concerns conflict with choices already made during design: CFB with Altium-like structure, sequential per-document Save All, and the large-board save target. The reviewers supplied credible alternatives: a simpler native encoding, immutable generations with a manifest pointer, and deferring the large benchmark. Their trade-offs should be visible in the ADRs and recovery/performance contracts. The review did **not** authorize replacing those accepted choices. B2, M2, M5, and M6 close the implementation gaps while preserving them.

## Traceability matrix

IDs refer to the numbered findings in each stage report. “Decision note” refers to the section immediately above; “scope note” means the reviewer recommendation is narrowed to the local first slice.

| Raw finding | Consolidated disposition |
| --- | --- |
| Stage 5-1 native format complexity | M6; B2; decision note |
| Stage 5-2 Save All false compromise | M2; decision note |
| Stage 5-3 large-board gate | M5; decision note |
| Stage 5-4 future hierarchy fixture | N2 |
| Stage 6-1 revision and recovery model | B3; M2 |
| Stage 6-2 validation failure boundary | B3 |
| Stage 6-3 test points | B1 |
| Stage 6-4 cross-client undo | B3 |
| Stage 6-5 abbreviations | N1 |
| Stage 7-1 risks and mitigations | B5 |
| Stage 7-2 client access boundary | M1; scope note |
| Stage 7-3 human/agent contention | B3; M1 |
| Stage 7-4 save recovery classification | M2; B3 |
| Stage 7-5 CFB trade-off | M6; B2; decision note |
| Stage 7-6 reproducible board | B1 |
| Stage 7-7 interaction scale | M5 |
| Stage 7-8 author attribution | N1 |
| Stage 7-9 repeated Open Questions | N1 |
| Stage 7-10 future-proofing caveat | N2 |
| Stage 7-11 repeated observation qualification | N1 |
| Stage 7-12 repeated format caveat | N1 |
| Stage 8-1 native persistence confirmation | M6; B2; decision note |
| Stage 8-2 recovery confirmation | M2; decision note |
| Stage 8-3 scale confirmation | M5; decision note |
| Stage 8-4 security remedy scope | M1; scope note |
| Stage 8-5 provisional inventory | M4 |
| Stage 9-1 reference fixture | B1 |
| Stage 9-2 native schema | B2 |
| Stage 9-3 command/ECO contracts | B3 |
| Stage 9-4 rules and outputs | B4 |
| Stage 9-5 session protocol | M1 |
| Stage 9-6 UI interactions | M3 |
| Stage 9-7 recovery state machine | M2 |
| Stage 9-8 intermediate gates | M4 |
| Stage 9-9 dependency selection | M4 |
| Stage 9-10 performance wording | M5 |
| Stage 9-11 cross-platform checks | M3; M5 |
| Stage 9-12 three-pin wording | N1 |
| Stage 9-13 test evidence wording | N2 |

## Report files

- [Stage 5 — initial zoom out](zoom_out_report.md)
- [Stage 6 — comprehension](comprehension_report.md)
- [Stage 7 — critics](critic_report.md)
- [Stage 8 — intermediate zoom out](intermediate_zoom_out_report.md)
- [Stage 9 — implementation readiness](implementation_readiness_report.md)

## Post-review progress (2026-11-28)

The [first-slice workflow reference](docs/specs/ui.md) and [workflow matrix](docs/specs/workflow-matrix.md) now derive the visible journey from current Altium documentation. The [domain contract](docs/specs/domain.md) records identity and authority rules; the [ECO contract](docs/specs/eco.md) records proposal, row validation, execution, and stale-revision behavior. These are drafts, so B2–B4 and the remaining major work are not marked resolved. The ECO research also clarified an Altium behavior absent from the original design: valid change rows can execute while invalid rows remain unapplied. The design and workflow reference now state that behavior.
