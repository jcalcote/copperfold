# R08 · Validate circuitry and set design requirements

2026-12-21 · [Contract](../specs/retro-08-validation.md) · 636677e

## Before corrections

Tagged routed Power IO in disposable copies. Ran real MCP stdio. Clean erc_run returned no findings. Set ERC_MULTIPLE_NET_NAMES to warning, set project clearance to 0.23 mm, verified the corresponding manifest record, removed that ID and confirmed empty source constraints. Input examples passed advertised schemas. Missing revision and stale replay failed without advancing the revision. Three accepted revisions.

On another copy set ERC_FLOATING_NET_LABEL to warning, placed REPAIR at (32,80) mm without a wire or pin and saved. MCP returned one warning with label ID and coordinates. Linux X11 Project → Validate PCB Project opened Messages automatically with the warning alone and changed available sheet area. Right-click on the row showed no context menu. [Public Validation](https://www.altium.com/documentation/altium-designer/schematic/design-validation) checked 2026-12-21 requires automatic display for error and fatal, manual access for warnings. It also describes grouping, clearing, export and specific No ERC via context.

## Design review · 00a0e0f8

Independent inventory from v0.1.0, current code and R01e, public validation, project options, constraint manager, both tutorials, board rule chapters and dialog images. The wider violation appendix, full DRC, high-speed setup and Workspace synchronization were outside this comparison.

- D1 major. Add the missing capture tutorial and Passive × Unconnected axis including the single-pin stub.
- D2 major. Enumerate actual nine rules including unused subparts. Preserve the native default difference and test the explicit warning.
- D3 major. Require staged Options, correct focused project, cancel and bulk mode edits.
- D4 blocking. Distinguish each pin's owner and position in details, even across sheets and repeated symbols. Cover reporting and recovery.
- D5 blocking. Account for all 18 project selections and both testpoint stages, including signed expansions and manufacturing impact.
- D6 major. Pin the tagged seven-track width result and inherited reset. Verify label repair and save scope.
- D7 major. Check all ordinary manager entry paths, class, draft, stale and width-only reset behavior.

The [register](../plans/deferred-capabilities.md) assigns directive authoring, expanded matrix axes and advanced editing to DC-066–068. DC-054 covers automatic class generation and directive transfer.

Reviewer rejected the initial D6 direction on 04e16d18. Confirmed VIN12 exists in the tagged desktop readback and the original matrix adds 12V_INPUT. Independent design approval on c93afe59.

## First implementation · 16de97ee

- Focused locked engine tests rule_coverage, physical, fabrication_rules, testpoints and requirements passed 59 tests. Desktop Clippy with warnings denied and locked desktop build passed.
- Engineering. I ran the four advertised MCP tools again, including stale replay and invalid revision handling. On a separate disposable routed copy I enabled pair_Passive_Unconnected as Warning, replaced the first wire with a short stub from (22.54,35) to (25,35) mm. Got separate matrix targets for J1 pin 1 with its stub and F1 pin 1 left open. Verified their distinct object and pin IDs, shared sheet and file, and separate positions.
- Linux X11, 1280 × 800. I repeated Project → Validate PCB Project on the saved floating REPAIR copy. Yellow warning marker and status, dock stayed closed. Panels → Messages, context controls, double click row focused and selected the label. Delete gave stale status. Run ERC and Save All produced zero findings, also confirmed through attached CLI. Implementer separately exercised Cancel after Passive × Unconnected edit, Installation Defaults and OK, automatic error opening and navigation via the detail after enlarging Messages. Both the default dock height and the default Options view can obscure controls.
- I repeated the tagged +5V exercise before and after the change. Schematic Design → Constraint Manager → Source Rules, Minimum, +5V, 0.60 mm, Set Net Width and Save Source Rules. Checked the new manifest disclosure. DRC clean before transfer. Update PCB Document → Validate Changes → Execute Changes, one update, attached CLI reported seven narrow tracks. Saved and repeated using Use Inherited Width. One removal, DRC clean, revision 4 and synchronized repeat. Implementer independently ran the same count through MCP.
- Linux X11. P, N, Tab, entered 12V_INPUT, resumed and placed at J1.1 on VIN12. Project → Validate opened Messages for the error. Enlarged dock. Project → Project Options → Error Reporting changed Nets with multiple names to Warning. OK then Validate. Row showed Warning. Selecting it exposed both details at (22.54,35) and (27,35) mm. Double-click on 12V_INPUT, Delete, rerun and Save All. Attached MCP returned revision 3 with the original 17 components, 28 wires, 20 labels, 35 bindings and 8 junctions. Original VIN12 intact.
- Additional blocking case. In a disposable tagged project set project width maximum 0.55, +5V maximum 0.70 and +5V minimum 0.60 mm. Full selection was valid. Omitting the 0.70 row also validated and executed. Attached MCP document readback showed only 0.55 and 0.60 applied. Removing the 0.70 source override also succeeded and advanced revision. Both paths must protect inherited limits.
- Capture tutorial adaptation. Used tagged C1.2, C2.2 and C3.2 on one GND wire with the middle capacitor on a short stub. Set Passive × Unconnected to Error through MCP and reopened in the Linux desktop. Project validation clean. Selected the spanning wire, Delete and Validate opened seven results. Attached CLI identified each of the three pins independently, one floating GND, one single-contact net on C2 and two extra required-pin findings on C1 and C3. The tagged capacitors require connection. The engine's optional three-passive fixture separately isolates the matrix axis. Ctrl+Z marked the old report stale and attached ERC returned clean.

## Independent implementation review · 16de97ee

Changes requested. The reviewer independently exercised child-sheet and off-sheet navigation, click-to-clear, stale Options, invalid pair rejection, fatal matrix, managed Ctrl+Q (10 mil to 0.254 mm), context paste, bad maximum rejection and removal recovery. First width transfer gave seven narrow tracks.

- IR1 blocking. After +5V minimum 0.60, project maximum 0.55 accepted, saved, validated and executed on legacy project. Empty repeat despite conflict. Include selective execution and removal above.
- IR2 major. Default window obscures Messages details and Options confirmation.
- IR3 major. Duplicate pad reporting retains only the second pin by inspection. Require both anchors.
- IR4 minor. Outside-sheet warning obscures a floating-label error at (−81,92) mm while hover reports the error.

## Retest · 637d38ba

IR1–4 passed independent retest. 101 focused cases across physical, rule_coverage, requirements, kicad_rules, routing_styles, fabrication_rules and testpoints, desktop Clippy and shared locked build passed.

- IR1. Reviewer repeated seven-track case. Rejected project maximum 0.55. A 0.65 net maximum allowed full transfer. Omission failed validation and execution. Removing the necessary override was rejected without revision change. Safe removal sequence, transfer and clean repeat passed. I repeated the separate 0.70 case. Both conflicting enabled rows invalid, full selection valid, no applied constraints on rejected execution and unchanged revision on rejected removal. Focused tests cover legacy, managed and rules modes.
- IR2. I repeated the three-capacitor deletion at 1280 × 800. C1 pin 2 and coordinates immediately visible beside the selected row, OK and Cancel visible at the top of Options. Independent reviewer navigated from the default details to the off-sheet label.
- IR3. Independent regression confirmed distinct pin targets for duplicate pad, legitimate multi-pad control clean. Both GUI links on that fault still unverified.
- IR4. Independent retest confirmed orange error marker and corresponding hover over the outside warning.
- IR5 minor. I found width diagnostics exposed Rust Option values and internal counts. Independent reviewer confirmed. Display named dimensional limits.

## Final candidate · c0114491

IR5 passed independent attached MCP retest. Conflict reads “+5V width conflict · minimum 0.60 mm, maximum 0.55 mm”. Only the valid minimum remained. I repeated selective transfer and removal, and repeated desktop Power IO Source Rules from a fresh copy with attached DRC. Counts at revisions 0, 1, 2 and 4 were 0, 0, 7 and 0. Empty repeat comparison.

Limits. Reuse [R01e tutorial](retro-01-constraint-mode.md) for the full Power class and both setup paths. This pass exercised the narrower managed edit and legacy round trip. It did not independently replay every manager tab, project switch, imported default, threshold, testpoint, alternate entry, export, user default or multi-selection path in the desktop. The tagged three-pin desktop control has required pins. Optional pins and duplicate-pad detail targets have engine evidence. No Windows or macOS interaction claims. Reconcile unobserved entries at R15.

Combined acceptance on c0114491. Formatting, locked workspace build, all-target Clippy with warnings denied, locked workspace tests (1,093 passed, 20 ignored), MCP and isolated Linux desktop smoke, parity validation (121 workflows, seven snapshots) and Windows GNU compile check passed. Local logs in `target/retro/ercA`.
