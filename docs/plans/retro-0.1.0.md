# Requalifying the 0.1.0 feature set

[Release order and review policy](retrospective.md)

Historical scope [v0.1.0](https://github.com/jcalcote/copperfold/tree/v0.1.0) at d6f1e5f. Repair current main starting at 59bb19c. No changes to historical releases. Run the [milestone process](../../.agents/skills/copperfold-milestone/SKILL.md) serially. Preserve later work. Require fresh independent reviews even for apparently working behavior. Reopen affected scenarios after later changes.

## Coverage and exit

Reconcile tag release notes and RC checks, all 19 entries under docs/specs, W01–14 and their subcases, desktop menus, pointer/keyboard paths, engine commands, CLI actions and 105 MCP definitions against current behavior. Reproduce the tool list with `git show v0.1.0:apps/copperfold/src/mcp.rs | sed -n '/^fn definitions/,/^fn arg_id/p' | grep -oE '"eda\.[a-z0-9_]+"'`. Record each retained, superseded or missing capability against a reviewed requirement. Explicitly account for removed paths. The queue below groups work, it is not evidence of completeness. Expand groups into separately reviewed workflows as needed.

Require paired interaction and result checks, fault recovery and independent retest, including upgraded fixture copies and the blank-board tutorial. Publish no retroactive certification. Any failed required check or unmapped original capability holds completion. Track wider AD gaps with impact and named owner. Keep publication separate.

## Mandatory design coverage review

For each workflow derive an independent list of user tasks from public Altium documentation **before** using existing code or the starter contract to bound expectations. Include tutorial steps, dialog images for each relevant mode, context menus, shortcuts, preferences, alternate paths, subsequent edits and recovery. Record what could not be located. Compare source → requirements → implementation as well as implementation → requirements → source. Classify documented, inferred, Copperfold-only and genuinely separate workflows. Include counterexamples. A matching menu name cannot establish coverage.

Apply the [scope decision](retrospective.md#scope-of-retrospective-fixes) after R03b-S. Require full coverage for missing steps of the original task. Keep independent discovery broad and record separate user goals below. Reopen earlier approvals for contradictory evidence. A required child still blocks its parent until it passes.

## Adjacent capabilities

Use the [deferred capabilities register](deferred-capabilities.md) for this and every later audit. DC-001 through DC-020 record the initial dispositions. These supersede earlier assignments for separate tasks, including the R03 and R07a extensions. Reconcile at R15. Keep all required regression checks.

## R01 · Local PCB project creation

Baseline 59bb19c · [contract](../specs/retro-01-create.md) · [record](../verification/retro-01-create.md). Reopened fc5cffb after source coverage check. Required children below. Local creation accepted 2026-12-21 after all children.

### R01a · Safe populated starter

Baseline 59bb19c. See parent contract and record. Contract 7ec9969 approved after recheck. Independent implementation review and architect acceptance passed. Continue R01b.

### R01b · Local project options

Baseline dcb40dc · [contract](../specs/retro-01-options.md) · [record](../verification/retro-01-options.md). C4–5. Contract e4aabd6 approved. Independent implementation review and architect acceptance passed. Continue R01c.

### R01c · Empty project and first documents

Baseline 171ec29 · [contract](../specs/retro-01-empty.md) · [record](../verification/retro-01-empty.md). C6, Filter tutorial. Contract 524736d approved after independent recheck. Independent implementation review and integrated checks passed after three corrections. Continue R01d.

### R01d · Local project templates

C7. R01d1 project templates and automated document naming · baseline b0c0ed1 · [contract](../specs/retro-01-templates.md) · [record](../verification/retro-01-templates.md). Contract ec4fe45 approved on recheck. Independent implementation review and integration passed after four corrections. R01d2 document defaults required separately.

### R01d2 · Document defaults

Baseline 0d8453e · [contract](../specs/retro-01-defaults.md) · [record](../verification/retro-01-defaults.md). T5 reopened and resolved by R01d2a–g for supported local editors. Required in order, each independently reviewed.

- R01d2a · Defaults controls and schematic. Contract 0224b81 approved after recheck. Implementation a5201684 approved after three corrections and independent retest. Linux integration passed.
- R01d2b · PCB from file. Baseline 47f673f · [contract](../specs/retro-01-pcb-default.md) · [record](../verification/retro-01-pcb-default.md). Design 8cfc098 approved on recheck. Implementation e19f5ce approved after corrections. Linux integration passed.
- R01d2c · Output Job. Baseline 6c65823 · [contract](../specs/retro-01-job-default.md) · [record](../verification/retro-01-job-default.md). Design 9538aba approved after recheck. Implementation 05413d84 approved after corrections. Linux integration passed.
- R01d2d · Draftsman document. Baseline d9584ab · [contract](../specs/retro-01-drawing-default.md) · [record](../verification/retro-01-drawing-default.md). Design 34924281 approved on recheck. Implementation a828969a approved after corrections. Linux integration passed.
- R01d2e · Footprint library settings. Baseline 0e16031 · [contract](../specs/retro-01-footprint-default.md) · [record](../verification/retro-01-footprint-default.md). Design 24d71e37 approved on recheck. Implementation 6721783d approved after corrections. Linux integration passed.
- R01d2f · Symbol. Baseline b73b371 · [contract](../specs/retro-01-symbol-default.md) · [record](../verification/retro-01-symbol-default.md). Design 4fc6d87d approved on recheck. Implementation 9365534e approved after corrections. Linux integration passed.
- R01d2g · ActiveBOM and simultaneous default regression. Baseline 9c4b3e2 · [contract](../specs/retro-01-bom-default.md) · [record](../verification/retro-01-bom-default.md). Design approved 958dceb3. Implementation 6d9d6ca4 approved after retest. Linux integration passed. Continue R01e.

### R01e · PCB constraint mode

C9, project setup and downstream rules presentation with R08. Required. Verify both paths and reopen before parent acceptance.
Baseline e47673a · [contract](../specs/retro-01-constraint-mode.md) · [record](../verification/retro-01-constraint-mode.md). Design 4f9d8e4e approved after recheck. Implementation 1795f273 approved after eight fixes. Linux acceptance passed. Continue R02.

## R02 · Open and manage native projects

### R02a · Find and open local projects

Baseline baee93a · [contract](../specs/retro-02-open.md) · [record](../verification/retro-02-open.md). Design eca408c4 and implementation bd46ec70 approved after recheck. Linux integration passed. Continue R02b.

### R02b1 · Open and activate project documents

Baseline ebae891 · [contract](../specs/retro-02-documents.md) · [record](../verification/retro-02-documents.md). Design 9973b88b and implementation f2e3ad40 approved after recheck. Linux integration passed. Continue R02b2.

### R02b2 · Open libraries as project members

Baseline 96b20ed · [contract](../specs/retro-02-libraries.md) · [record](../verification/retro-02-libraries.md). Independent review approved a01f4100 after seven findings on 7e042e67. Implementation 219294f4 independently approved after corrections. Linux integration checked. Continue R02b3.

### R02b3 · Open files outside the project

Baseline 3e68ecd · [contract](../specs/retro-02-files.md) · [record](../verification/retro-02-files.md). Design 9f9b46a0 approved after four findings on 1b24acc1. F1–5 approved on ce5aeadc, Linux integrated. Stale undelivered X11 input tracked for R03. F6 covered by R02b3b and R02b3c.

### R02b3b · Independent editing and save

Baseline 241be08 · [contract](../specs/retro-02-edit-files.md) · [record](../verification/retro-02-edit-files.md). E1–4 design cf12438b approved after five findings on 726d1686. Independent review approved 7be3d2ae after three major findings and a parallel gate correction. Linux checks passed. E5–6 covered by R02b3c.

### R02b3c · Edit libraries and place free symbols

Baseline c04360b · [contract](../specs/retro-02-free-parts.md) · [record](../verification/retro-02-free-parts.md). E5–6 design approved on b1c2004f after five amendments to f1fa958a. Implementation afbcb847 independently approved after fixes. Integrated on Linux. R04 to examine a triangular gap in imported 74HC02 NOR artwork at high zoom.

### R02b4 · Manage local project membership

Baseline b2fdeeb · [contract](../specs/retro-02-membership.md) · [record](../verification/retro-02-membership.md). Design approved on 0ffec2cb after six findings on 4da86c68. A independently approved on 0b77a2b7 after four findings. Linux integrated. B design c93dd88a approved after D6 on 1c6d312. B independently approved on cbaabe1c after four fixes. Linux integrated. Continue R02c.

### R02c · Multiple projects and project groups

Baseline 02cacab · [contract](../specs/retro-02-groups.md) · [record](../verification/retro-02-groups.md). Design af5e1de4 independently approved after six findings on b12bdea5. A independently approved on db5962ba after six findings and Linux integration. B design rechecked af5e1de4 on 923ed3a, B independently approved on edd35bca after three findings and Linux retest. C design af5e1de4 rechecked on 6e8db66. C approved 0ceb3da7 after two findings and independent Linux retest. Integrated A–C evidence in review record. R03, R04–05 and R14 retain cross-checks. R02d next.

### R02d · Save, copy, rename and close

Baseline fccbe68 · [contract](../specs/retro-02-save.md) · [record](../verification/retro-02-save.md). Design 46f95773 independently approved after six findings on 3d017f13. A accepted on Linux at 38f42445 after A1–4, independent retest and 937 passing workspace tests. B on 1fe38c0 reopened for five design findings, amended and independently approved at 0513e05e. Focus clarification approved at 9723b6d6. B accepted at e210d29d after B1, D3 and B2 corrections to bbd6fb30 and independent retest, 944 passing tests. C on 34a7ca3 in implementation after independent amendment review b5690c3f resolved five findings in c4d19c55. C accepted at 0fb3c956 after corrections to aaf9cc8a for C3, C6 and C7 and independent recheck. 952 workspace tests passed. D on b02eabc independently approved design 044cf9a2 after six findings in 493fef50. Integrated Linux acceptance at 4db09c0d after independent D-I1–3 retest of corrections to 34e29e8d. 961 tests passed. Continue with R02e.

### R02e · Backup, history and recovery

Baseline 5539c77 · [contract](../specs/retro-02-recovery.md) · [record](../verification/retro-02-recovery.md). Independent design review approved 129374bb after D1–8 on d28f9bdb. A accepted on Linux at 61c3f25f after independent A-I1–7 rechecks of 62e340fa and 7f20d0f8. Combined suite passed with 969 tests. B on 72e1295 design reviewed at 911493d8, befa95d2 and approved c38f8341. Accepted on Linux at 620ce93d after B-I1–9 independent rechecks (fbd372ce, bb082a40) and corrected test fixture. C on 7cb4939 independently approved at 042e996f after C-D1–4 on a63f6b1a. Accepted after C-I1–4 retest of 7c3cd5e9 at ab9c0bd3 and fixture recheck 6d2bde6c. D on 7086f6d approved at 9a104ccb after D-D1–5 on 9943f190. D implementation approved on Linux at 5d314d47 after seven grouped corrections on 03af798c, test fixture independently rechecked at 828ba1da. Strict recovery and deletion follow-up on b98c49c independently approved at 37a2cb25. Linux acceptance passed.

### R02 reconciliation · 2026-12-21

Accepted the Linux local workflow. [Tagged document checks](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/verification/document-selection/README.md) align with R02a/b1 activation and reopening, R02b4 membership, R02d selective save, close and retry, and R02e restart and recovery. R02c supersedes the original one-project limit. [Recovery evidence](../verification/retro-02-recovery.md) includes the original routed Power IO fixture and all eight tool paths in the table below. R03 owns cross-editor selection, R10 owns layer inspection, R14 retains protocol and revision checks. Preserve unverified alternate entries in individual records and revisit the connected journey at R15.

## R03 · Workspace and editor interaction

- R03a · W11, ENV-001. [Panel layout](../specs/retro-03-panels.md) and [review](../verification/retro-03-panels.md). Baseline a743ef2. Independent design approval at 8589ba15 after D1–7 on e69e2d56 and Navigator correction on 9573591f. Accepted locally on Linux after independent retest of b35110cd and combined gates. Document tabs follow in R03b.
- R03b · W11 W14 ENV-002. [Document regions and windows](../specs/retro-03-windows.md) and [review](../verification/retro-03-windows.md). Baseline f2e5312. Design approved at 7231e73a after D1–6 on 5a05bd94. Linux checks accepted at 167d9d84 after IR1–3 and combined gates. Includes R02d C overflow hit targets.
- R03b-I · W11 W14 ENV-002. [Insight and Projects](../specs/retro-03-insight.md) and [review](../verification/retro-03-insight.md). Baseline fac6142. Design approved at a139b29e after D1–6 on 26e3e344 and D1 correction on 918fdf8e. Accepted locally after independent retest of ee318d0a and combined gates.
- R03b-S · W11 W14 LAY-002 LAY-009. [Stackup](../specs/retro-03-stackup.md) and [review](../verification/retro-03-stackup.md). Baseline 27302e6. Design approved at 5dc70017 after D1–6 on e6e41ce1. Accepted locally on Linux after independent retest of 152946f6 and combined gates.
- R03c · Navigation, command interruption, keyboard, mouse and preferences for tagged tasks. Check R02b3 stale X11 delivery, active settings persistence and existing navigation behavior. [Contract](../specs/retro-03-navigation.md) and [review](../verification/retro-03-navigation.md). Baseline b0d815b (code unchanged at 2347497). Design approved at 4abcbc90 after D1–6 on 4688ac6b. Local batch 2e173345 passed IR1–2 retest and combined gates. R05 retains multipart and ambiguous lookup checks. Reconcile unobserved paths at R15. Carry selection settings and filtered-only bounds to R03d, placement and paste to R05, and wire settings to R06.
- R03d · Selection, filter, Properties, find and cross-probe. Include original object tools and selection portions of the tagged document exercise. R10 separately verifies dense layer inspection. Retest IN5 highlights for regressions. [Contract](../specs/retro-03-selection.md) and [review](../verification/retro-03-selection.md). Baseline 3d8e72d. Design approved c77c71c4 after D1–6 on 4c16b8a8. Accepted local batch 0b5c1713 after A1–3 and IR1–5 retest and combined gates. Carry unobserved interaction routes to R15.

## R04 · Component acquisition

[Contract](../specs/retro-04-parts.md) and [review](../verification/retro-04-parts.md). Baseline 2ccbe91. Design approved at 5911cb95 after D1–D6 on d15f7c3a. IR1–8 independently closed, batch 43619761 passed combined gates. DC-038–044 track adjacent work. R05 next.

## R05 · Edit and reuse a wired selection

[Contract](../specs/retro-05-editing.md) and [review](../verification/retro-05-editing.md). Baseline 3dbe737. Design approved at 84889b4e after D1–7. IR1–6 independently closed on 6456e4a9. Combined gates passed. R06 next. Carry D6 Components Cut Wires to R06 and PCB arrange_components to R10.

## R06 · Sheet setup and wiring

[Contract](../specs/retro-06-wiring.md) and [review](../verification/retro-06-wiring.md). Baseline b5b4caf. Design approved at 54124fca after D1–8 on 21e40940. IR1–6 independently closed at a0587cac and IR7 at e44168f4. Combined gates passed. DC-052–058 registered. Reconcile remaining interactions at R15. Next R07.

## R07 · Hierarchy, interfaces and transfer

[Contract](../specs/retro-07-hierarchy.md) and [review](../verification/retro-07-hierarchy.md). Baseline d6e2991. Design approved at 9a59c60d after D1–6 on d249fe2b. IR1–8 closed on independent retests through b4742b61. Combined gates passed. Reconcile unobserved interactions at R15. DC-055 transferred to 0.2.0 for physical channels. Next R08.

## R08 · Validation and constraints

[Contract](../specs/retro-08-validation.md) and [review](../verification/retro-08-validation.md). Baseline 636677e. Design approved at c93afe59 after D1–7 on 00a0e0f8 and D6 correction on 04e16d18. IR1–5 closed through c0114491. Combined gates passed. Reconcile unobserved controls at R15. DC-066–068 remain open. Next R09.

## R09 · Synchronization and swaps

[Contract](../specs/retro-09-eco.md) and [review](../verification/retro-09-eco.md). Baseline 50f9020. Design approved at c635b91d after D1–6 on 9c42dd29. IR1–6 closed through 4efad912. Combined gates passed. Reconcile unobserved paths at R15. DC-069–075 remain open. Next R10.

## R10 · Edit and inspect the board

[Contract](../specs/retro-10-board.md) and [review](../verification/retro-10-board.md). Baseline b86cf51. Design approved at 31ea5b74 after D1–9 on 72a9c2c8. IR1–7 closed through 1167c694. Combined gates passed. Reconcile unobserved paths at R15. DC-076–084 remain open. Next R11.

## R11 · Route and revise two-layer copper

[Contract](../specs/retro-11-routing.md) and [review](../verification/retro-11-routing.md). Baseline 91b3348. Design approved at 2b017c10 after B1–2 and D3–6 on 4521a5b1. IR1–5 and A1–2 closed through 3bb95e3c. Combined gates passed. Reconcile unobserved paths at R15. DC-085–094 remain open. Next R12.

## R12 · Check a PCB and prove electrical test access

[Contract](../specs/retro-12-checks.md) and [review](../verification/retro-12-checks.md). Baseline 4d16b73. Design approved at 17f3e139 after B1–2 and D1–5 on 9a8426c7. IR1–5 and A1 closed on fb35bb64. Combined gates passed. Reconcile unobserved paths at R15. DC-095–100 remain open. Next R13.

## R13 · Local outputs and populations

[Contract](../specs/retro-13-outputs.md) and [review](../verification/retro-13-outputs.md). Baseline f638fef. Design approved at 9b4e1025 after B1–3 and D1–4 on 83a1f760. IR1–2 closed on 8f88f5a6. Combined gates passed on e68320fd. Reconcile unobserved paths at R15. DC-101–105 remain open. Next R14.

## R14 · Desktop, CLI and MCP session

[Contract](../specs/retro-14-session.md) and [review](../verification/retro-14-session.md). Baseline 38e6eb9. Design approved at 418c7688 after D1–6 on 1cea193c. IR1–3 and A1 closed. Accepted a286e30d after combined gates. DC-106–113 remain open. Next R15.

## R15 · Package and first-board reconciliation

Baseline 57d94ea. [Contract](../specs/retro-15-reconciliation.md) ea768f54 approved after D1–6. [Verification](../verification/retro-15-reconciliation.md) and [case index](../verification/retro-15-inventory.md). Independent return on fa320d53, D1, D4 and D5 corrections accepted at 02a714db. See the case index for platform and alternate-entry limits. Revisit channel assignments at 0.2.0.

## Queue

Historical assignment index. Follow the individual review records above and R15 for final disposition.

| Slot | Tagged scope | Matrix |
| --- | --- | --- |
| R03 | Workspace panels, layout, navigation, document pairing, filters and selection. Verify tagged Preferences controls. R03b covers R02d C overflow. | W11, W14 |
| R04 | Components, providers, passive sourcing, local library imports, pin and footprint fidelity | W02 |
| R05 | Placement, editing, annotations, selection sets, multipart units and swaps | W02 |
| R06 | Sheet format, grid, wiring, junctions and net labels, movement and repair | W03 |
| R07 | Hierarchy, terminal sync, sheet extraction and transfer | W03 |
| R07a | Check [child references](../specs/retro-02-save.md) through existing rename and hierarchy actions within R07. Repeated instances assigned above. | PRJ-007 |
| R08 | Validation, ERC modes, constraints, findings and repair | W04, W05 |
| R09 | ECO review and execution, split/merge, identity and gate swap reconciliation | W06 |
| R10 | Board outline, holes, placement, layer inspection, designators and pad overrides | W07, W14 |
| R11 | Two-layer routing, vias, push, slide, deformation, gloss and unroute | W08 |
| R12 | DRC, violation navigation, testpoint assignment and reports | W09 |
| R13 | Assembly variants, paste, BOM, fabrication, reports and independent CAM | W10 |
| R14 | Session ownership, versioned commands, CLI, MCP schemas, undo and redo across actors | W12, W13 |
| R15 | Independent reconciliation, packaged Power IO, Catalog Power IO and Logic Light from blank | W01–14 |

## Historical command cross-check

2026-12-20 · All 105 distinct tagged MCP tool names occur among the 182 definitions at 59bb19c. Presence only. R14 must challenge every tool's schema, revision, domain behavior and errors against its owning workflow, including direct and attached use. Common prefix `eda.` omitted.

| Owner | Original tools |
| --- | --- |
| R02 | `project_open`, `project_get`, `document_status`, `document_get`, `local_versions`, `restore_local_version`, `project_save_all`, `document_save` |
| R03 | `object_get`, `filter_objects`, `object_find` |
| R04 | `library_search`, `library_preview`, `library_import`, `library_update_units` |
| R05 | `arrange_components`, `schematic_annotate`, `schematic_set_component_values`, `schematic_set_part_options`, `schematic_pack_components`, `schematic_swap_package_units`, `schematic_set_component_unit`, `schematic_add_component`, `schematic_set_component`, `schematic_transform_component`, `schematic_reposition_selection`, `schematic_copy_selection`, `schematic_paste_selection`, `schematic_move_component`, `schematic_delete_component` |
| R06 | `schematic_move_junction`, `schematic_delete_junction`, `schematic_break_wire`, `schematic_set_page`, `schematic_set_grid`, `schematic_place_wire`, `schematic_set_wire_vertices`, `schematic_move_wire_segment`, `schematic_delete_wire`, `schematic_place_junction`, `schematic_set_net_label`, `schematic_delete_net_label`, `schematic_place_net_label` |
| R07 | `schematic_add_child_sheet`, `schematic_set_sheet_geometry`, `schematic_refactor_to_sheet`, `schematic_transfer_to_sheet`, `schematic_place_sheet_terminal`, `schematic_edit_sheet_terminal`, `schematic_synchronize_sheet_terminals` |
| R08 | `project_set_erc_mode`, `constraints_remove`, `constraints_set`, `erc_run` |
| R09 | `pcb_stage_gate_swap`, `pcb_resolve_gate_swap`, `eco_propose`, `eco_validate`, `eco_execute` |
| R10 | `arrange_components` (PCB handoff), `pcb_set_pad_expansions`, `pcb_set_designator_stroke`, `pcb_set_designator_style`, `pcb_set_mounting_hole`, `pcb_remove_mounting_hole`, `pcb_move_board_edge`, `pcb_set_board_outline`, `pcb_move_board`, `pcb_drag_component`, `pcb_move_component` |
| R11 | `pcb_set_via_tenting`, `pcb_set_via_dimensions`, `pcb_set_via_drills`, `pcb_unroute_connection`, `pcb_unroute_net`, `pcb_delete_routed_copper`, `pcb_set_track_widths`, `pcb_deform_route_corner`, `pcb_drag_route_junction`, `pcb_drag_via`, `pcb_slide_track_segment`, `pcb_gloss_tracks`, `pcb_commit_route`, `pcb_commit_route_with_vias` |
| R12 | `pcb_set_pad_probe_access`, `set_probe_style`, `set_probe_usage`, `pcb_set_testpoint`, `pcb_manage_testpoints`, `testpoint_report`, `drc_run` |
| R13 | `variant_create`, `variant_edit`, `variant_set_paste`, `variant_delete`, `variant_set_components`, `outputs_set_variant`, `outputs_set_fabrication`, `outputs_set_assembly`, `outputs_set`, `outputs_generate` |
| R14 | `history_actions`, `history_undo`, `history_redo`, `history_redo_tip`, `history_get` |

CLI coverage for R14 includes startup and desktop with and without a path, background and MCP ownership, project, filter, library-refresh/search/preview/import, erc, drc, eco, apply-eco, testpoints, save and export. R15 must exercise upgrade with fixtures from the original tag, independent of regenerated current fixtures.
