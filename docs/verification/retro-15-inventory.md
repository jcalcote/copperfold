# First-release coverage index

Original [tree d6f1e5f](https://github.com/jcalcote/copperfold/tree/v0.1.0) compared with 57d94ea. [R15 checks](retro-15-reconciliation.md) · [R01–14 evidence and tool assignments](../plans/retro-0.1.0.md) · [deferred tasks](../plans/deferred-capabilities.md). Use the original task ID to follow a regression across releases. M numbers below are pinned matrix line numbers, not milestones. An assignment records scope. Interaction credit extends only to actions actually exercised in the linked record. Open limits and external platform checks stay open.

## Entry points and specification files

| Tagged source | Current check and disposition |
| --- | --- |
| README.md lines 7–38, releases/0.1.0.md, verification/0.1.0-rc1.md | R15 D2–4. Linux package and starter. Windows and macOS runtime checks outstanding outside Linux. The `<Empty>` project has no pre-created documents. Use Copperfold starter for the historical walkthrough. |
| README.md lines 39–49 | R04 provider and file handoffs, R15 D4 live manufacturer workflow. External accounts, supplier availability and optional artwork rights remain separate. |
| README.md lines 50–55 | R05–13 and R15 D3,D5–6. Tagged two-layer design and outputs. |
| README.md lines 56–68, apps/copperfold/src/main.rs | R14 desktop, background, stdio and all thirteen CLI operations. R01–02 and R14 cover project create, fixture create, recover inspect and prior-copy. GUI startup with no arguments and direct paths repeated in R15. |
| README.md lines 69 onward | Workspace gates, licensing and package notices. No live license claims. |
| specs/README.md, reference-provenance.md | Index and reference policy across reviews. No licensed comparisons. |
| design-environment.md, ui.md, workflow-matrix.md | R01–03 workspace and task-specific interactions below. |
| domain.md, native-files.md, reference-board.md | R01–02, R07, R09, R14–15. Same identities, independent copies, scoped saves, recovery and upgrade. |
| library-import.md, part-providers.md, schematic-symbol-rendering.md, multi-part-components.md | R04–05 and R09. Embedded symbols, imported artwork, footprint and unit identity, swaps, provider control in R15. |
| rules.md, eco.md | R08–12. ERC and board checks, validated partial transfer and repair. |
| assembly-variants.md, outputs.md | R12–13, R15. Probe coverage, fitted population and independently decoded outputs. |
| commands.md, mcp.md, session.md | R14 and individual owner records. Current CLI and MCP use the same engine. |

## Surface changes

Compared the two revisions of crates/eda-engine/src/commands.rs. All 87 original Command variant names remain among 156. The original 105 MCP definitions remain among 187. R14 records actual positive calls in both modes. These counts are inventory controls only.

Literal button/menu scan of apps/copperfold/src/desktop found 230 distinct historical captions and 805 current captions. Of the 23 absent from the same literal call pattern, 19 still occur in current handlers. This scan does not cover dynamic formatting or user-defined shortcuts.

| Old entry | Current route and evidence scope |
| --- | --- |
| Accept Changes, Apply packaging changes | Reviewed annotation and package proposals → Accept Changes (Create ECO) → Validate/Execute, R05. No direct unchecked packing. |
| Apply Entry to Port, Apply Port to Entry, Open Child Sheet | R07 comparison and navigation handlers, compare.rs and navigate.rs. |
| Delete Net Label | R06 net_labels.rs. |
| Dock, Float, Recent Projects | R03 panel groups and R02 startup. R15 also used no-argument Open. |
| Edit Matches, Select Matches, Selected Objects | R03 selection, object_list.rs, query_panel.rs, similar.rs and ui.rs. |
| Fit Document, Fit Document (Ctrl+PgDn), Fit All Objects, Zoom In, Zoom Out | R03 navigation. Shortcut text is separate from the zoom command. |
| Generate Outputs, Generate content | R13 job and container controls. F9 exercised again in R15. |
| Local History…, Restore to Editor | R02 Storage Manager. R14 accessed Local History (Legacy) through History & Version Control. |
| Open ZIP… | R04 and R15. Open File… now accepts the KiCad ZIP. |
| Save Ctrl+S | R02 edit and scoped save. |

## Indexed matrix cases

The link for each ID opens the tagged source and its original evidence. The owner column points to the current review, including its unresolved items. M263 also uses R02 recovery and M191 uses R04 and R13 in addition to the designated checks.

| Original case | Task | Current owner |
| --- | --- | --- |
| [W01](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L12) | Create local PCB project and add documents | [R01/02](../plans/retro-0.1.0.md) |
| [W02](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L13) | Place and edit schematic components | [R05](retro-05-editing.md) |
| [W03](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L14) | Wire pins and label nets | [R06](retro-06-wiring.md) |
| [W04](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L15) | Validate schematic | [R08](retro-08-validation.md) |
| [W05](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L16) | Set schematic-side board constraints | [R08](retro-08-validation.md) |
| [W06](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L17) | Review and apply Update PCB ECO | [R09](retro-09-eco.md) |
| [W07](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L18) | Place PCB components | [R10](retro-10-board.md) |
| [W08](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L19) | Route a two-layer PCB manually | [R11](retro-11-routing.md) |
| [W09](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L20) | Run DRC and locate violations | [R12](retro-12-checks.md) |
| [W10](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L21) | Configure and generate fabrication outputs | [R13](retro-13-outputs.md) |
| [W14](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L22) | Inspect a dense PCB by layer and net | [R03](../plans/retro-0.1.0.md) |
| [W11](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L23) | Arrange supported panels | [R03](../plans/retro-0.1.0.md) |
| [W12](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L24) | Agent edits visible or background project | [R14](retro-14-session.md) |
| [W13](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L25) | Undo a committed agent edit in a visible project | [R14](retro-14-session.md) |
| [W02-01](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L33) | Orient a placed schematic component | [R05](retro-05-editing.md) |
| [W03-01](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L39) | Choose whether wires follow a component | [R05](retro-05-editing.md) |
| [W02-02](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L45) | Rearrange and reuse a wired selection | [R05](retro-05-editing.md) |
| [W03-02](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L51) | Refactor routed Power IO into parent and child schematics | [R07](retro-07-hierarchy.md) |
| [W06-01](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L59) | Split and merge a routed net | [R09](retro-09-eco.md) |
| [W07-01](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L65) | Drag a routed PCB component with connected tracks | [R11](retro-11-routing.md) |
| [W07-02](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L75) | Place by footprint origin or pad center and retain the pad entry | [R10](retro-10-board.md) |
| [W08-01](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L81) | Slide a trace through the line between its pads | [R11](retro-11-routing.md) |
| [W08-02](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L87) | HugNPush around fixed pads and Walkaround for new routes | [R11](retro-11-routing.md) |
| [W08-03](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L93) | Revise a routed board by adding a branch | [R11](retro-11-routing.md) |
| [W08-04](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L99) | Edit an existing branch and a layer transition | [R11](retro-11-routing.md) |
| [W08-05](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L105) | Shrink a 45° chamfer to its limit | [R11](retro-11-routing.md) |
| [W08-06](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L111) | Choose the routing layer and change sides | [R11](retro-11-routing.md) |
| [W08-07](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L115) | Chamfer a committed square corner | [R11](retro-11-routing.md) |
| [W14-01](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L119) | Find and isolate the working layer | [R03](../plans/retro-0.1.0.md) |
| [W14-02](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L123) | Choose overlapping PCB objects | [R03](../plans/retro-0.1.0.md) |
| [W14-03](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L127) | Read the silkscreen where copper crosses it | [R10](retro-10-board.md) |
| [M131](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L131) | Implementation evidence, 2026-11-28 | [R03](../plans/retro-0.1.0.md) |
| [M151](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L151) | Routed-fixture milestone, 2026-11-29 | [R11](retro-11-routing.md) |
| [M155](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L155) | Layout and corner continuation, 2026-11-29 | [R11](retro-11-routing.md) |
| [M169](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L169) | Zoom and schematic grid continuation, 2026-11-30 | [R05](retro-05-editing.md) |
| [M173](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L173) | Gate 4 desktop acceptance, 2026-11-30 | [R11](retro-11-routing.md) |
| [M181](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L181) | External component library, 2026-12-01 | [R04](retro-04-parts.md) |
| [M191](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L191) | Catalog Power IO board. | [R15](retro-15-reconciliation.md) |
| [M193](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L193) | W08, existing copper. | [R11](retro-11-routing.md) |
| [M195](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L195) | W08, Push Obstacles. | [R11](retro-11-routing.md) |
| [M197](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L197) | W07/W08, PCB working area and grid. | [R10](retro-10-board.md) |
| [M201](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L201) | W01, W02, W07, W11 and W14. | [R03](../plans/retro-0.1.0.md) |
| [M203](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L203) | W02–W04, net label repair. | [R06](retro-06-wiring.md) |
| [M205](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L205) | W02/W07, follow a component between drawings. | [R03](../plans/retro-0.1.0.md) |
| [M207](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L207) | W02/W07/W14, jump to a designator, pad or coordinate. | [R03](../plans/retro-0.1.0.md) |
| [M209](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L209) | W02/W07/W14, inspect a selection and recover the previous view. | [R03](../plans/retro-0.1.0.md) |
| [M211](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L211) | W02/W07/W14, find and edit similar objects. | [R03](../plans/retro-0.1.0.md) |
| [M213](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L213) | W08/W14, inspect a routed net and its terminals. | [R03](../plans/retro-0.1.0.md) |
| [M215](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L215) | W08, un-route one logical net across copper layers. | [R11](retro-11-routing.md) |
| [M217](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L217) | W02/W03/W04, trace a schematic net between its pins. | [R03](../plans/retro-0.1.0.md) |
| [M219](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L219) | W05/W06/W09, set and release a net-specific width constraint. | [R08](retro-08-validation.md) |
| [M221](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L221) | W06/W12, review and complete a partial engineering change order. | [R09](retro-09-eco.md) |
| [M223](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L223) | W11, save and recall a desktop panel layout. | [R03](../plans/retro-0.1.0.md) |
| [M225](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L225) | W02/W07, place components at exact coordinates. | [R10](retro-10-board.md) |
| [M227](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L227) | W08/W14, inspect and resize a routed via. | [R11](retro-11-routing.md) |
| [M229](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L229) | W07/W09/W14, measure pcb distances between snapped points. | [R10](retro-10-board.md) |
| [M231](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L231) | W07/W09/W10, place and revise nonplated mounting holes. | [R10](retro-10-board.md) |
| [M233](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L233) | W07/W14, locate board components by value or footprint. | [R03](../plans/retro-0.1.0.md) |
| [M235](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L235) | W10, generate reference-coordinate pick and place files. | [R13](retro-13-outputs.md) |
| [M237](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L237) | W10, preview and generate the project bill of materials. | [R13](retro-13-outputs.md) |
| [M239](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L239) | W10, inspect and verify generated output files in the desktop. | [R13](retro-13-outputs.md) |
| [M241](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L241) | W02/W07, cross-probe schematic pins and board pads in both directions. | [R03](../plans/retro-0.1.0.md) |
| [M243](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L243) | W03, move or remove explicit schematic junctions. | [R06](retro-06-wiring.md) |
| [M245](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L245) | W04, locate and repair conflicting names on a compiled net. | [R08](retro-08-validation.md) |
| [M247](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L247) | W04, configure schematic error reporting per project. | [R08](retro-08-validation.md) |
| [M249](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L249) | W02/W04/W06, review and apply schematic reference annotation. | [R05](retro-05-editing.md) |
| [M251](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L251) | W03, edit schematic wire vertices in a coordinate grid. | [R06](retro-06-wiring.md) |
| [M253](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L253) | W03, cut an interior gap with the schematic break wire tool. | [R06](retro-06-wiring.md) |
| [M255](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L255) | W07/W09/W10, resize a rectangular pcb by dragging its edges. | [R10](retro-10-board.md) |
| [M257](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L257) | W05/W09/W10, check drill spacing and mechanical hole edge clearance. | [R12](retro-12-checks.md) |
| [M259](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L259) | W09, browse pcb rule violations and locate offending copper. | [R12](retro-12-checks.md) |
| [M261](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L261) | W08/W09/W10, remove exact duplicate vias and reuse existing layer transitions. | [R11](retro-11-routing.md) |
| [M263](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L263) | W11/W12/W13, restore a retained design document into the live editor. | [R14](retro-14-session.md) |
| [M265](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L265) | W07/W09/W10 · Reshape a board corner. | [R10](retro-10-board.md) |
| [M267](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L267) | W07/W10 · Insert and remove perimeter vertices. | [R10](retro-10-board.md) |
| [M269](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L269) | W07/W10 · Redefine a board perimeter. | [R10](retro-10-board.md) |
| [M271](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L271) | W07/W09 · Move the board shape independently. | [R10](retro-10-board.md) |
| [M273](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L273) | W07/W08/W10 · Move a routed board. | [R10](retro-10-board.md) |
| [M275](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L275) | W07/W10/W14 · Inspect board specifications and layer usage. | [R10](retro-10-board.md) |
| [M277](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L277) | W08/W14 · Follow routed nets from a board-wide report. | [R03](../plans/retro-0.1.0.md) |
| [M279](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L279) | W08/W14 · Measure a selected copper path. | [R11](retro-11-routing.md) |
| [M281](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L281) | W09/W14 · Measure clearance between copper primitives. | [R10](retro-10-board.md) |
| [M283](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L283) | W08/W09/W14 · Select physically connected copper. | [R03](../plans/retro-0.1.0.md) |
| [M285](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L285) | W07/W09/W10 · Locate drilled features by hole size. | [R03](../plans/retro-0.1.0.md) |
| [M287](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L287) | W07/W09/W10 · Revise a via drill group. | [R11](retro-11-routing.md) |
| [M289](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L289) | W05/W06/W09/W10 · Check plated annular rings. | [R12](retro-12-checks.md) |
| [M291](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L291) | W05/W06/W09/W10 · Check fabrication drill size limits. | [R12](retro-12-checks.md) |
| [M293](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L293) | W05/W06/W10 · Set solder mask expansion independently per side. | [R10](retro-10-board.md) |
| [M295](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L295) | W05/W06/W09/W10 · Verify solder mask slivers on each side. | [R12](retro-12-checks.md) |
| [M297](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L297) | W09/W10/W14 · Inspect solder mask apertures on the PCB. | [R10](retro-10-board.md) |
| [M299](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L299) | W07/W08/W14 · Control connection lines by net or component. | [R03](../plans/retro-0.1.0.md) |
| [M301](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L301) | W02/W03 · Show branching connections at schematic pins. | [R06](retro-06-wiring.md) |
| [M303](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L303) | W11/W12/W13 · Identify and reverse an agent edit. | [R14](retro-14-session.md) |
| [M305](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L305) | W05/W06/W09/W10 · Prepare two-sided assembly artwork. | [R13](retro-13-outputs.md) |
| [M307](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L307) | W07/W09/W10/W11 · Correct a plotted designator. | [R10](retro-10-board.md) |
| [M309](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L309) | W07/W09/W10 · Override individual process apertures. | [R10](retro-10-board.md) |
| [M311](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L311) | W02/W07/W09/W10/W11/W14 · Select related objects and repair artwork. | [R10](retro-10-board.md) |
| [M313](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L313) | W02/W07/W10/W11/W12 · Release multiple populations of Power IO. | [R13](retro-13-outputs.md) |
| [M315](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L315) | W02/W07/W10/W12/W14 · Inspect and release the same two populations with different stencils. | [R13](retro-13-outputs.md) |
| [M317](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L317) | W07/W09/W10 electrical test access, 2026-12-03. | [R12](retro-12-checks.md) |
| [M319](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L319) | W02/W07/W08 query-based inspection. | [R03](../plans/retro-0.1.0.md) |
| [M321](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L321) | W02/W07 batch placement. | [R05](retro-05-editing.md) |
| [M323](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L323) | W09/W10 drill review and bare-board netlist. | [R13](retro-13-outputs.md) |
| [M325](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L325) | W06/W07/W09/W10 probe rules and repair. | [R12](retro-12-checks.md) |
| [M327](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L327) | W07/W09/W10/W11/W14 · Inspect and release reviewed probe coverage. | [R12](retro-12-checks.md) |
| [M329](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L329) | W01/W02/W07/W08/W11/W14 · Edit with both drawings visible. | [R03](../plans/retro-0.1.0.md) |
| [M331](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L331) | W03/W04 · Slide a labeled schematic segment. | [R06](retro-06-wiring.md) |
| [M333](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L333) | W03/W04 · Move a rail with four T-junctions. | [R06](retro-06-wiring.md) |
| [M335](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L335) | W02/W03/W06/W07/W08/W09 · Insert a series resistor into routed Power IO. | [R06](retro-06-wiring.md) |
| [M337](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L337) | W02/W03 · Read pin numbers on all four sides of a component. | [R05](retro-05-editing.md) |
| [M339](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L339) | W02-01 · Keep selection corners aligned after orientation changes. | [R05](retro-05-editing.md) |
| [M341](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L341) | Official LibrePCB catalog | [R04](retro-04-parts.md) |
| [M347](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L347) | W02/W06 · Shared-signal lands. | [R04](retro-04-parts.md) |
| [M351](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L351) | SnapMagic downloaded part import | [R04](retro-04-parts.md) |
| [M357](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L357) | W01 · Launch and create a local project. | [R01/02](../plans/retro-0.1.0.md) |
| [M359](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L359) | W01 · New project naming. | [R01/02](../plans/retro-0.1.0.md) |
| [M361](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L361) | W02 · Delete a schematic selection. | [R05](retro-05-editing.md) |
| [M363](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L363) | W02 · Pin annotations. | [R04](retro-04-parts.md) |
| [M365](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L365) | W02/W06 · Imported logic symbols. | [R04](retro-04-parts.md) |
| [M367](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L367) | W02/W06 · DIP footprint silkscreen arc. | [R04](retro-04-parts.md) |
| [M369](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L369) | W02/W06 · Place a split 74HC02. | [R05](retro-05-editing.md) |
| [M371](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L371) | W02/W06 · Package editing and library evidence. | [R05](retro-05-editing.md) |
| [M374](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L374) | W06 · PCB gate swapping and schematic back-annotation. | [R09](retro-09-eco.md) |
| [M376](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L376) | W07 · Pick up a DIP by its body. | [R10](retro-10-board.md) |
| [M378](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L378) | EasyEDA manufacturer part search | [R04](retro-04-parts.md) |
| [M380](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L380) | W02/W06 · Linux desktop. | [R04](retro-04-parts.md) |
| [M382](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L382) | Coverage. | [R04](retro-04-parts.md) |
| [M384](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L384) | W02 · Local KiCad file import. | [R04](retro-04-parts.md) |
| [M386](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L386) | Logic Light from a blank sheet | [R15](retro-15-reconciliation.md) |
| [M388](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L388) | W01–W10 · Linux desktop. | [R15](retro-15-reconciliation.md) |
| [M390](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L390) | Logic Light interaction audit. | [R15](retro-15-reconciliation.md) |
| [M392](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L392) | First-board interaction fixes (W01–W04, W06–W10). | [R15](retro-15-reconciliation.md) |
| [M394](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L394) | Fixed-resistor sourcing · 2026-12-08 | [R04](retro-04-parts.md) |
| [M404](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L404) | Mouser desktop search · 2026-12-08 | [R04](retro-04-parts.md) |
| [M414](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L414) | DigiKey browser handoff · 2026-12-10 | [R04](retro-04-parts.md) |
| [M423](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L423) | Part provider integration · 2026-12-10 | [R04](retro-04-parts.md) |
| [M432](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L432) | KiCad footprint properties and pin-one marking · 2026-12-10 | [R04](retro-04-parts.md) |
| [M440](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L440) | Imported schematic artwork · 2026-12-10 | [R04](retro-04-parts.md) |
| [M447](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L447) | Formatted symbol annotations and fills · 2026-12-10 | [R04](retro-04-parts.md) |
| [M454](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L454) | KiCad library import compatibility · 2026-12-10 | [R04](retro-04-parts.md) |
| [M463](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L463) | First-board editing gestures · 2026-12-10 | [R15](retro-15-reconciliation.md) |
| [M476](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L476) | Packaged preview · 2026-12-10 | [R15](retro-15-reconciliation.md) |
| [M483](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L483) | Windows desktop startup · 2026-12-11 | [R15](retro-15-reconciliation.md) |

## Reading the checkpoints

For each row the linked report supplies the exercised entry, design result, recovery and remaining limits. Use the committed reports as of 57d94ea, including R01–03's individual subreviews linked from the plan. Tagged evidence stays historical where no new exercise is recorded. The following limits apply across rows even when another route passed.

| Owner and last workflow commit | Follow-on and observation boundary |
| --- | --- |
| R01–03 through 2ccbe91 | Create, switch, navigate and recover documents. Separate reports for templates, editor arrangements, panels, selection and navigation. Synthetic wheel events do not verify hardware cadence. Native desktop window behavior on other platforms remains open. |
| R04 3dbe737, R05 b5b4caf | Import, place, edit, reuse and annotate. R15 adds actual STM32 and inverter trials. Supplier credentials, browser and wallet handoffs and all alternate catalog models remain unverified. |
| R06 d6e2991, R07 636677e | Wire, repair and transfer across sheets. M335 additionally replayed with mixed desktop and MCP in R15. No claim for every graphical entry from that replay. |
| R08 50f9020, R09 b86cf51 | Locate, correct and recompare. Both duplicate-pad GUI links together unobserved. Independent board comments tracked as DC-075. |
| R10 91b3348, R11 4d16b73 | Place and revise routes, cancel and restore. R15 repeats actual board edits, anchored stops and layer switches. Device-specific wheel timing and alternate shortcuts outside those records remain open. |
| R12 f638fef, R13 38e6eb9 | Diagnose, repair, regenerate. R15 adds actual tutorial runs and independent electrical comparison. Full mask and clearance walkthrough, warning-only output interaction, interruption and every alternate job origin remain unverified. |
| R14 57d94ea | Connect, edit, recover and reattach. No cross-account or exhaustive interruption testing. |
| R15 57d94ea | Updated tutorial and independent current package trials. Exhaustive keyboard traversal was not repeated. Windows and macOS require native runs. |

### Paragraphs beneath the tagged headings

Line IDs refer to the [tagged matrix](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L131). These cross-references supplement the heading index when the individual paragraphs belong to different reviews.

| Paragraph IDs | Current disposition |
| --- | --- |
| M133, M139, M153 | R02, R14 and D2–3. Native file regressions and upgrade, failed save and retry, CLI and packaged controls. |
| M135 | Benchmark history only. No extrapolation of the historical warm track-only result. |
| M137, M141, M143, M145, M147, M149 | R02–03 and D2–3. Panels, navigation, opening and saving, actual isolated desktop runs supersede the early incomplete walkthrough. |
| M157, M161, M163, M165, M167, M171, M199 | R03 navigation and R05–06. Sheet border, zoom, grid and selection, connected component moves and wire repair. Preserve historical screenshots as examples only. |
| M159, M175, M177, M179 | R01–03 and R09–15. Route corner modes and geometry, working copies and recovery. Separate fresh build from a blank starter in D5–6. |
| M183, M185, M187, M189, M343, M345, M349, M353, M355 | R04 and R09. Local files, BC817, cache, registry, multi-pad transfers and package controls. The historical 129-device survey, ST and switch search results and individual supplier ZIPs are historical inputs. No implication of current availability or individual Linux replay of each download. |
| M412, M416, M461 | Source notes under M404, M414 and M454. Provider handoff and KiCad import limits as in R04. |
| M465, M474 | R06 and R11, D5–6. Pause and resume during wire, placement and routing, committed versus unfinished geometry. |
| M109 (W08-05), M179, M295 | See the scaled desktop, slide and mask replay in the [review corrections](retro-15-reconciliation.md#independent-review-corrections). Interrupted save reconstruction covered separately by R02 and R14. |
| M388, M469, M470, M471, M472 | [Logic Light](logic-light/README.md), including second transfer and the individual component, wire, component pickup and track pause checks. |
| M398 | Original clean-install gap superseded by public search, R04 P,P → 20k and 1k. |
| M399 | R04 placed the qualified 0603 part. The exact axial order code and mounting are covered by [sourced placement](../../crates/eda-engine/tests/sourced_placement.rs), not a repeat of the historical two-part desktop query. |
| M400 | Same regression transfers both types and tests separate ordering identity. R13 verifies actual BOM production. No fresh desktop export of this exact pair. |
| M401 | Same regression reopens both geometries offline, including the axial drill. Historical screenshot for exact SKU interaction only. |
| M402 | Tagged integration superseded by the browser action in [part providers](../specs/part-providers.md). Transport fixture authenticated_requests_filter_before_paging_and_select_exact_order_code passed. Neither credentialed endpoint queried. |
| M408, M409, M410 | R04 and sourced placement tests. Personal Mouser key, wallet and live service outcomes remain historical, no credentials requested. |
| M420, M421 | R04 browser handoff and digikey_search_preserves_orderable_suffixes_in_one_query_value. Browser launch itself unverified. |
| M427, M428, M429, M430 | R04 file cancellation and passive qualification, R15 D4 IC acquisition and disconnected readback. Original live offers can change. |
| M436, M437, M438 | R04 ZIP path and D4 STM32. No new corpus-wide availability or geometry claim. |
| M444, M445, M451, M452, M458, M459 | R04 import controls and symbol tests. Historical graphics and stacked pin samples were not each placed interactively again. |
| M480, M481 | D4 live and offline tests. |
| M487, M488, M489 | D2 platform limits and R14 entry points. Windows double-click and console behavior still require native observation. |

### Handoff

All 113 [DC entries](../plans/deferred-capabilities.md) remain open with their original owners and checks. Revisit DC-009 (retarget), DC-025 (physical lookup) and DC-055 (compiled nets) at the 0.2.0 channel review. Do not count these tasks as exercised by single-sheet navigation. The first local repair commit dcb40dc was dated 2026-12-20 23:41 MST. The first R15 review finished about 24 hours later, including interruptions. This is elapsed history, not measured engineer effort. Earlier reviews split common infrastructure across 28 R01–03 records. Later workflows R04–14 used one report each. R15's first implementation review found coverage omissions in D1, D4 and D5, with no new reproduced product failure.
