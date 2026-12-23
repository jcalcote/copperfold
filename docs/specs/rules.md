# First-slice electrical and board rules

**Status:** Implemented subset. See the [rule inventory and evidence](rule-coverage.md) for current coverage.
**Scope:** The Altium Designer clone's first power and I/O board; a deliberately small subset of Altium checks.

Altium presents schematic validation in Messages and PCB checks through online/batch DRC. Its Constraint Manager exposes supported design requirements in tables. Our checks use the same authoritative project state from desktop, CLI, and MCP. [Altium schematic validation](https://www.altium.com/documentation/altium-designer/schematic/design-validation) · [Altium DRC](https://www.altium.com/documentation/altium-designer/tutorial/verifying-board-design) · [Altium Constraint Manager](https://www.altium.com/documentation/altium-designer/sch-pcb/constraint-manager)

## Finding shape and execution

Each finding has `rule_id`, severity (`fatal`, `error` or `warning`), document ID, one or more object IDs, optional board/sheet coordinate, measured and required values with units where applicable, and a plain-language explanation. Findings are sorted by rule ID, document ID, then object ID for deterministic CLI/MCP output. A check result names the exact source document revisions. Running ERC/DRC does not mutate design state. Clearing a displayed marker does not clear the underlying violation; a fresh check recomputes it.

Project Options → Error Reporting sets ERC severity or No Report. Batch DRC supports filtering and reports omitted checks, including optional numeric rules without limits. DRC has no per-rule severity editor. A disabled rule emits no finding. A malformed rule setting is a command error, not a DRC finding. Incomplete electrical or board design remains editable; findings do not reject ordinary mutations. [Command boundary](commands.md)

## Electrical rule checks (ERC)

| ID | Predicate | Default severity | Fixture case |
| --- | --- | --- | --- |
| `ERC_SHEET_INTERFACE` | A sheet entry or child port lacks a counterpart with the same name and I/O type on the referenced interface. | error | Rename only the child IO_IN port to SENSE. |
| `ERC_REQUIRED_PIN_UNCONNECTED` | A pin marked `required` has no electrically connected wire, label, or net member other than itself. Explicit `no_connect` pins are exempt. | error | Remove the output connector's 5 V wire. |
| `ERC_OUTPUT_CONFLICT` | One compiled net contains two distinct output pins, or two power-output pins, without an explicit allowed override. Passive pins do not count as outputs. | error | Join regulator output and a second synthetic power-output pin. |
| `ERC_DUPLICATE_DESIGNATOR` | Two component instances in the same project have the same nonempty designator after case-insensitive comparison. | error | Give two resistors the same designator. |
| `ERC_MISSING_FOOTPRINT` | A placed component intended for PCB transfer has no footprint binding or the referenced footprint is absent. | error | Clear the LED footprint binding. |
| `ERC_UNMAPPED_PIN` | A schematic pin lacks a mapped pad in its bound footprint, or two pins on one symbol claim the same pad. A terminal may bind several distinct pads. | error | Change U2 pin 4 mapping to nonexistent pad 9. |

The first-slice pin electrical types are `input`, `output`, `passive`, `power_input`, `power_output`, and `no_connect`. The fixture defines which pins are required. Power-output to ordinary input is allowed. The rule set is intentionally smaller than Altium's full Error Reporting and Connection Matrix; later parity rows add more combinations. Altium's Connection Matrix provides the reference for reporting output/output conflicts. [Altium validation settings](https://www.altium.com/documentation/altium-designer/schematic/design-validation)

## Board design rule checks (DRC)

The reference two-layer board uses millimeter values below. These are **fixture constraints** chosen by the implementation team for repeatable software checks, not universal manufacturer limits. Geometry uses native fixed-point coordinates; comparisons are exact integer/rational comparisons until the final Euclidean distance step. Pads are closed rectangles or circles, tracks are closed capsules of their stated width, vias are closed annuli, and board outline is a simple closed polygon. Minimum feature dimensions must be positive. Net antennae tolerance can be zero.

| ID | Predicate | Fixture threshold | Default severity |
| --- | --- | --- | --- |
| `DRC_NET_ANTENNAE` | Free or via-ended stub length exceeds the applied tolerance. | 0 mm | error |
| `DRC_INCOMPLETE_CONNECTION` | [Optional batch check](011-m03.md) for a poor same-net contact, grouped under Un-Routed Net. | off | error |
| `DRC_UNROUTED` | For each net, conductive pads, tracks, vias and [assigned fixed copper](fixed-copper.md) on its allowed layers form more than one connected copper component. Report the shortest remaining connection between components. | Fully connected | error |
| `DRC_CLEARANCE` | Minimum edge-to-edge distance between copper belonging to different nets on the same copper layer is below threshold. | 0.20 mm | error |
| `DRC_TRACK_WIDTH` | A track's stored width is below the effective rule for its net/layer. | 0.25 mm default; 0.50 mm for `VIN12`, `VIN_FUSED`, and `+5V` | error |
| `DRC_DRILL_COPPER` | Distance from the drilled hole edge to unrelated copper on a traversed layer is below threshold; do not flag copper of the drilled pad/via's own net. | 0.25 mm | error |
| `DRC_BOARD_EDGE` | Copper edge is closer than threshold to the board outline or lies outside it. | 0.25 mm | error |
| `DRC_OUTSIDE_BOARD` | A track or via center/shape is outside the closed board polygon. | Must be inside | error |

For minimum distances, touching shapes have distance zero. A violation occurs on strict `< threshold`; equality passes. `DRC_CLEARANCE` ignores two copper shapes of the same net and intentionally connected pads within one footprint. `DRC_BOARD_EDGE` applies to pads, tracks, and vias, including the full width/diameter, not just center lines. `DRC_UNROUTED` counts a through-hole pad or via as a connection between top and bottom copper where its layer mask permits it. A route's displayed connection lines are derived from the same graph used by `DRC_UNROUTED`.

## Constraint precedence and transfer

For 0.5.0, [PCB physical rules](physical-rules.md) apply above the inherited values described below. Review the final value per layer under Applicable Rules.

For the first slice, a net-specific width overrides the project default; all other first-slice thresholds are project-wide. The Constraint Manager view presents defaults and overrides in a table. Schematic-side supported constraints transfer to the PCB through ECO rows; unsaved constraint changes must be saved before the transfer proposal. The PCB's effective rules are the checker inputs. This limited precedence is a subset of Altium's table-based constraint workflow. [Constraint Manager transfer](https://www.altium.com/documentation/altium-designer/sch-pcb/constraint-manager) · [ECO contract](eco.md)

## Deterministic test cases

1. The authored reference fixture passes the five ERC checks and six DRC checks after routing. Its exact objects and net map are in [reference-board.md](reference-board.md).
2. Each seeded fault listed above emits its one expected rule ID with affected object IDs and coordinates when applicable. Repairing the fault removes that finding on the next check.
3. Create one track at 0.249 mm and another at 0.250 mm under a 0.250 mm rule. Only the former fails. Create copper gaps of 0.199 and 0.200 mm; only the former fails.
4. A same-net via joining top and bottom copper closes an unrouted connection; an unrelated via does not.
5. A disabled rule emits no finding from the same geometry. Desktop, CLI, and MCP return identical sorted findings for one source revision vector.

**Power IO evidence, 2026-11-30.** For each disconnected net, the engine reports the two closest copper objects on different islands by plan-view edge distance in native units. Object UUIDs break ties. Round non-plated mounting holes are checked against copper on both layers under `DRC_DRILL_COPPER`. The regression exercises an IO_IN branch break, a clearance error and a mounting hole over a via. [Gate 5 checks](../verification/gate5-power-io/README.md#faults-and-recovery)

A schematic net label connects matching names case-insensitively within its sheet. ERC checks each label's own anchor for a pin contact or wire segment. An unattached label produces `ERC_FLOATING_NET_LABEL` with its ID and location even when another label on the same sheet shares the name. Checked 2026-12-03. [Validation](https://www.altium.com/documentation/altium-designer/schematic/design-validation) · [Net identifier scope and pin contact](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity)

For navigation, a width finding marks a point on the undersized track. Copper and drill clearance findings locate the facing geometry or its intersection. A board-edge finding locates the nearest outline edge relative to the affected copper. An open connection locates the isolated pad when one exists, otherwise the gap between the closest islands. Schematic pin findings locate the affected instance's transformed pin position. The desktop shows measured and required lengths in millimeters.

ERC_MULTIPLE_NET_NAMES identifies the net labels on a compiled net with more than one distinct case-insensitive name. Its location and associated label IDs support navigation from Messages to the identifiers involved.

Project Options → Error Reporting sets the report mode of each supported schematic rule. No Report suppresses its findings. Warning, Error and Fatal Error retain navigable findings with the chosen severity. The project manifest stores overrides in `extension.erc`. Existing projects use the original Error default.

DRC_HOLE_CLEARANCE checks the finished circular bores of through-hole pads, vias and mechanical holes against one another, independently of their electrical nets. New projects start with a 0.25 mm rule. Earlier projects acquire the check by adding the project constraint and transferring it through ECO. DRC_BOARD_EDGE also checks the full nonplated bore against the board perimeter.

### Plated annular ring

A positive project-level `DRC_ANNULAR_RING` constraint participates in ECO and applies to concentric through-hole pads and vias on the board. For a round concentric hole the engine measures half the smaller land span minus the drill radius. For a plated slot it also accounts for the position of the slot ends. Equality passes. Each failing plated object contributes one located finding. Nonplated holes have no annular ring.

### Plotted legend checks, 2026-12-03

Project rules may specify minimum designator stroke width, clearance between different components’ legends, and clearance from legend to an actual solder mask opening. Batch DRC uses the same plotted strokes as Gerber generation, checks each face independently and marks the closest failing location for each owner or pair. Solder mask expansion affects the clearance calculation. Intra-footprint graphic collisions, font options, and extended object scoping remain open. [Altium manufacturing rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/manufacturing)

### Local pad and via mask settings, 2026-12-03

A placed pad may override solder mask radial expansion and a surface-mount pad may also override stencil expansion. Clearing a field restores the corresponding rule. PCB via Properties can tent either face independently, including on a selection of multiple vias. Tenting removes the opening on that side from artwork, inspection and DRC. Drilling and copper connectivity still use the via. Exact duplicate cleanup distinguishes vias with different tenting. [Altium mask rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/mask)

## Testpoint style and usage

Each testing stage has a project style rule with independent allowed faces, allowed site types, minimum exposed land size, maximum bore, minimum center-to-edge distance, fixture grid and minimum same-face center spacing. Zero disables a length constraint. The grid uses native units relative to the board coordinate origin. Placed pads must expose copper outside the bore. Users may prioritize pads or vias before the exposed-width search. The assignment process considers points it has just placed as well as pre-existing points.

A stage's project usage rule sets the minimum number of accessible physical sites per net. A net-specific rule overrides it. Zero prohibits testpoints. Removing the net rule restores inheritance. A pad or via assigned on both sides counts once toward the minimum. The manager preserves existing assignments until the user clears them. Without a usage rule, automatic assignment seeks one point per requested net on the chosen face and DRC has no minimum count to enforce.

Use Tools → Testpoint Manager → Testpoint Rules, edit the project rule, then Review PCB Update to validate and execute its ECO. DRC, assignment, the coverage CSV and board inspection use the applied PCB constraints. Incomplete required coverage locates a constituent on the net. Illegal assigned sites remain locatable. Show on PCB draws a crosshair at each stage assignment on the active copper face. The native rules stream and manifest preserve the style and usage settings through the existing constraint representation. Style uses native integer lengths. Usage uses a site count.

Reference checked 2026-12-03. [Testpoint Rule Types](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/testpoint) and [Testpoint Manager and testpoint-related queries](https://www.altium.com/documentation/altium-designer/pcb/adding-testpoints). Physical body envelopes, custom fixture origins and rule priority among arbitrary query scopes are open.

## Production rehearsal · 2026-12-14

Check for a driving output sharing a net with a power output as well as multiple outputs of the same kind. A wired electrical NoConnect pin and a wired explicitly excluded pin use the same configurable ERC rule. Distinct nets in direct copper contact violate clearance even at zero configured separation. [Altium PCB connectivity](https://www.altium.com/documentation/altium-designer/pcb/understanding-connectivity) and [polygon connection rules](https://www.altium.com/documentation/altium-designer/pcb/signal-layer-polygons) checked 2026-12-14. These checks do not establish correct part selection, package pin functions or fabrication capability.

The public [Altium connection matrix and validation workflow](https://www.altium.com/documentation/altium-designer/schematic/design-validation), reviewed 2026-12-14, informs the supported ERC pair checks. A complete configurable pin-type matrix remains open.

## Coverage audit · 2026-12-14

Use the [public reference inventory](rule-coverage.md) and [ADR 0025](../adr/0025-rule-coverage.md) when changing validation. The following defaults extend the first-slice table.

| ID | Condition | Default |
| --- | --- | --- |
| `ERC_FLOATING_WIRE` | Wire network without a pin or terminal | Warning |
| `ERC_SINGLE_PIN_NET` | Wired or named net with only one physical pin | Warning |
| `ERC_FLOATING_INPUT` | Disconnected optional input or power input | Warning |
| `ERC_UNDRIVEN_NET` | No explicit driving pin, including potentially valid external sources | No Report |
| `ERC_GENERIC_COMPONENT` | Generic component awaiting designer review | Error |
| `ERC_UNANNOTATED` | Component needs annotation | Error |
| `ERC_DUPLICATE_TERMINAL` | Duplicate port or sheet entry within its scope | Error |

A shared net exemption requires an actual net identity. Two unassigned pads still require separation. Include footprint copper regions, drills and slots in the applicable board checks. Compare filled and stroked overlay and mask graphics on the same face by owner before clipping. See the inventory for exclusions and the pin conflict policy.

## Routing via style

Project constraints `VIA_DIAMETER_MIN`, `VIA_DIAMETER_PREFERRED`, `VIA_DIAMETER_MAX` and equivalent `VIA_DRILL_*` lengths reach the board via ECO. The [interactive router](pcb-routing.md) uses applied settings. Missing limits default to the preferred size for cycling. In the absence of an explicit preference, use the previous diameter of twice the incoming width or 0.60 mm, whichever is larger, and a 0.30 mm drill, clamped to explicit limits. New vias must also pass hole and annular ring limits. An unusable size blocks the transition. DRC_ROUTING_VIA_STYLE flags existing vias outside explicit inclusive limits. A preference alone does not fail DRC. Via templates and net-specific styles remain open.

## Net Antennae

[Altium manufacturing rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/manufacturing) reviewed 2026-12-16 specify a required, net-level check for unterminated copper including stubs ending at a via. Copperfold uses zero tolerance by default, including for existing projects. Set a nonnegative project limit in mm or mil with `DRC_NET_ANTENNAE` and transfer it by ECO. The desktop rule editor uses mm. Only a measured length above the limit fails. The rule applies even when the track is locked or the net has Preserve Loops enabled. [Automatic cleanup](pcb-routing.md#remove-net-antennas) has a narrower scope and always preserves via-ended stubs.

Trace from an exposed end to the next pad, via, branch or connected end using native centerline length through bends and width changes. Round once to native units. Check actual same-net endpoint contacts and filled polygons on the relevant layers. Report an isolated chain once. The diagnostic includes the free tip, participating tracks, terminal via if present, measured length and limit. Probe it in Messages using Locate violation. Batch filtering only affects the interactive report. MCP and the fabrication check still use all applied rules.

[V04](retro-v04-cleanup.md), 2026-12-22. Use Tools → Design Rule Check → Manufacturing → Net Antennae. Routed arcs use the same contact chords as the PCB connectivity test, with circular length for measurement. Exact junctions in arbitrary grazing overlaps and distances through a filled face remain open. [M03](011-m03.md), 2026-12-23 adds Online. Per-net overrides remain open (DC-209).

Double-click a violation in Messages or choose Locate violation. A stub may share a track record with valid routing. Delete from that diagnostic selection refuses to erase a larger run. Use Route → Un-Route → Connection only if the preview isolates the free arm. Otherwise reroute between pads first. On a straight section passing through a land off center, measure to the projection of its center. Recheck after editing. See [W09-01](workflow-matrix.md#w09-01).

## 0.7.0 schematic validation

[Altium project validation](https://www.altium.com/documentation/altium-designer/schematic/design-validation) reviewed 2026-12-18. Open Project → Project Options → Connection Matrix. Click a cell to cycle No Report, Warning, Error and Fatal. A dot identifies an override. Right-click and choose **Inherit this cell**. Output and power-output pair defaults follow Error Reporting. Other pairs default to No Report. No-connect, floating and undriven checks stay independent. Pin pairs and pin-to-Unconnected combinations are configurable. Port and sheet-entry combinations remain open. OK applies the staged settings together. The change supports Undo and persists in the manifest after saving. MCP uses eda.project_set_erc_mode with pair_Input_Passive or another alphabetically ordered pair of electrical type names and mode inherit to clear a cell. Each compiled net yields at most one finding per active type pair, deduplicating repeated physical pins.

Check sheet names and hierarchical roots before repeated-channel expansion. Compare placed package units for conflicting hidden supplies and visibility. Distinct compiled nets sharing an exact name are an error. A repeated label on one compiled net is valid. Power port scope review is opt-in because Copperfold retains global supply semantics. Drawing-page checks cover electrical object anchors and wire and bus vertices, excluding artwork extents. Off-grid is opt-in with one native unit tolerance.

Explicit differential directives are checked against compiled drawing IDs before physical transfer. ERC_PAIR_MEMBER reports absent anchors, collapsed members and reuse across pairs. Net suffixes alone do not declare a pair.

## Optional board checks · R5–R8

Reviewed Altium [electrical](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/electrical), [manufacturing](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/manufacturing), [SMT](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/smt), [placement](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/placement) and [high-speed rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/high-speed) on 2026-12-18.

Design → Constraint Manager → Clearance & Escape stores optional checks in board.routing.planning. Use Apply PCB Rules. All three default off.

- check_unassigned checks component copper pads without an assigned net or touching track. Intentional spares may need review. A physical touch does not assign the pad to a net.
- min_angle_deg (1–180) checks same-net, same-layer straight track angles using the shared junction graph. It includes branches inside a record. Equality passes. Preview and changed-object guards use the batch predicate. Curved primitives and area corners remain open.
- max_plane_um measures the shortest routed centerline from surface lands on stack plane nets to a drilled land touching the filled plane. Count bends, ignore adjacent disconnected vias. A missing verifiable path is reported separately. Paths through off-center contacts, intermediate layers, arcs or area copper may need manual inspection. No assigned plane means no applicable net.
- Rooms and Locks → Rooms stores required_bottom by component ID in board.placement. Select top, bottom or either. Batch placement review and automated placement screening use these limits. Altium documents permitted layers as a batch check and explicitly lists component orientation as inactive in DRC. Leave manual moves possible.

Manual route preview now checks permitted layers and uses the batch native clearance rounding and zero-distance contact test. The existing differential, impedance, neck-down, timing and manufacturing checks retain the limitations in the rule inventory. See R16 below for the supported daisy-chain stub measurements.

[X03](retro-x03-integrity.md), 2026-12-22. Distinguish outside, crossing and contained copper. A positive clearance is meaningful only inside the board and outside cutouts. Even zero clearance requires containment in Copperfold. Tangency gives zero gap. Locate outside pads at the land instead of halfway to the outline. Recheck affected waiver keys after correcting measurements. Generated neck-down and retrace widths must fit exact copper gaps, even when a manually entered value would pass after native rounding. Check the permitted routing foil when starting a route as well as extending it.

## DRC review and waivers · R9

[Reference, gestures and acceptance](retro-x04-waivers.md), reviewed 2026-12-22. With PCB focus use Tools → Design Rule Check or T,D,R to run. T,M resets markers. Messages steps through visible findings with Ctrl+Shift+F3 and Ctrl+Shift+F4. Double-click a message to locate. Right-click a single result in Messages or PCB Rules And Violations to waive it. On the idle board use Shift+V over a violation or Tools → Browse Violations. Violation Details offers the same individual decision. During routing Shift+V remains via size selection.

Check the primitives in the confirmation, enter an optional local author and a required reason. Escape or Cancel abandons the draft. The reason requirement is stricter than Altium. Applying or revoking reruns the check. Clear Hide waived to inspect waived entries, or use Saved waivers in Messages to revoke after repair. Active, waived and raw counts refer to the displayed report scope. Check omitted and truncated counts before relying on them.

Copperfold stores a reason under the digest of the raw finding in the project manifest. The digest includes the rule, document, sorted object IDs, position, severity, measurement, threshold and explanation where present. It describes the finding, not the entire geometry. Identical reported evidence may recur after edits. A new waiver requires a unique live match and a fresh project revision. Undo restores the prior record. Counts, raw DRC, routing and fabrication checks retain all evidence.

Use eda.drc_review to list keys, reasons, unavailable checks, ERC modes and pin pairs. Use eda.drc_set_waiver with expected_revision, key, enabled and reason. Revoke with false and an empty reason. Standard eda.drc_run stays unfiltered.

## R14–R16 validation controls

Reviewed 2026-12-18 against Altium’s public [manufacturing](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/manufacturing), [mask](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/mask), [plane](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/plane), [schematic validation](https://www.altium.com/documentation/altium-designer/schematic/design-validation), [routing](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/routing) and [high-speed](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/high-speed) references. The controls and measurements below define Copperfold’s supported subset. No live comparison.

### R14 · Fabrication

In Design → Constraint Manager → Clearance & Escape, opt into either process check and Apply PCB Rules. Both are off on older boards. The native planning settings also travel through the shared routing policy.

- `check_apertures` reports DRC_PROCESS_OPENING when plot expansion consumes the entire generated land opening. Include standalone pads as well as footprint pads. Check mask on the relevant faces and paste for undrilled single-sided lands. Respect explicit closed and custom windows. DRC_PASTE_BRIDGE detects touching same-face paste openings from distinct owners including process artwork. This does not qualify the minimum web within a single graphic or every assembly variant.
- `check_thermals` reports DRC_THERMAL_SPOKES for interrupted expected spoke centerlines after pour reconstruction. Test the selected orientation and two or four arms from each eligible pad or via through the relief into the final copper, including island holes. Exclude shelved pours and centers outside the pour or in cutouts. Each arm needs continuous copper from just inside the actual land edge through the relief. A void at the pad center alone cannot reject all arms. Follow the finding to the polygon layer and affected pad or via. Review intentional omissions near edges. This check cannot establish full spoke width or etch margin.

### R15 · Schematic integrity

Project → Project Options → Error Reporting controls three additional checks, initially Error. ERC_SHEET_REFERENCE checks reachable missing targets and cycles before repeated-channel expansion. Some missing files prevent loading altogether. ERC_PACKAGE_CONFLICT checks units sharing a package for disagreement in family, reference, value or footprint and repeated non-shared slots. ERC_BUS_SCALAR flags scalar ports or sheet entries on a bus trunk without a resolved scalar member connection. A crossing wire alone does not supply a tap. Run Validate PCB Project again after repair.

### R16 · Topology and coupled routes

In Routing Topology select a daisy topology and enable Maximum stub length (µm) on the net. With no limit the check is inactive. DRC_DAISY_STUB follows a free end or intermediate pad to the first branch, stopping at intervening pads and exempting chain endpoints according to the connection order. A free tail beyond the load neither hides the branch nor increases its measured length. The measured path follows track bends and via transitions without barrel length. The same constraint applies during route review and batch DRC. Off-center contacts, arcs, pours and ambiguous loops need separate review.

Pair checks compare via layer spans even at equal via counts. Parallel portions outside the coupling window contribute to the configured uncoupled-length check. Short escapes need no blanket spacing failure. [X08](retro-x08-signals.md), 2026-12-23. Parallel exposure sums qualifying same-layer lengths per measured and opposing net along the path. Overlapping projections count once per opponent. The largest sum determines failure. Differential pair nets are excluded on either side. Recheck existing designs after upgrading. This is a geometric approximation without electrical signal analysis.

## PCB constraint workflow · R01e

[Creation, manager, Rules and migration references](retro-01-constraint-mode.md#evidence-checked-2026-12-21) checked 2026-12-21. The following applies to PRJ-001 and RUL-002. The older mixed window and **Apply PCB Rules** instructions still apply to projects without a saved workflow.

- In **File → New → Project**, choose **Constraint Management** for separate project and PCB Constraint Manager tabs. Clear it for PCB **Design → Rules** and schematic **Design → Source Rules**. Source Rules is Copperfold's table equivalent for supported schematic requirements. The project options show the chosen workflow.
- In **Preferences → System → General → Advanced**, search for **System.ConstraintManager** to change the default for future projects. Both it and **ConstraintManager.ProjectMigrationWizard** initially default to true. Templates with an explicit workflow initially follow the template. A project template containing synchronized classes requires Constraint Management. PCB configuration defaults continue to omit rules as disclosed during selection.
- The saved project manifest uses the section `extension.constraint_flow` with mode `managed` or `rules`. Projects without the section keep the mixed editor. KiCad project conversion records Rules. The CLI uses `copperfold project create <directory> <name> [managed|rules]`, default managed.
- To migrate a saved Rules project, enable the wizard, save all documents and use **Design → Migrate Project to Constraint Manager Flow** on a schematic or PCB. **Migrate Project** changes only the workflow and project revision. The new editor reads the same source and applied constraints, board policy, priorities and implicit defaults. A missing width maximum remains unbounded. Incompatible scopes and conflicting values require correction first. Use an earlier separate copy for recovery. Undo and ordinary revision restore cannot switch workflows.
- **Save** in the project tab writes the manifest, including any grouped documents. Double-click **Settings → Constraints** to reopen it. The manifest replaces the separate Constraints.xml file. **Save to PCB** applies the PCB working copy to the session. Save the PCB or use **Save All** to persist board changes. A stale editor requires **Refresh** and review. Unsaved working copies block forward ECO proposal, validation and execution across attached clients. Discarding a draft also invalidates previous proposals.

See [physical rules](physical-rules.md#source-and-board-editors--r01e) for the precedence, transfer and automation contract.

## Validation and source editing · 2026-12-21

[R08](retro-08-validation.md) and [ADR 0122](../adr/0122-validation-targets.md). Project Options → Error Reporting supports grouped selection, Ctrl and Shift, selected and page-wide changes, installation reset and explicit personal defaults. Connection Matrix uses the same four report modes. Click to cycle or right-click for **Inherit this cell** and bulk commands. The additional Unconnected column has keys such as `pair_Passive_Unconnected`. Existing intentional no-connects retain their own check. Apply the complete draft with OK, then save the project.

An error or fatal result opens Messages. A warning alone leaves the panel available through View and Panels. Select a message to inspect its affected objects. Double-click the message for the first target or a detail for its own target. Coordinates in the display use mm and report JSON uses native units. Copy, clear, group, sort and export operate on displayed results. The JSON export requires a new file. Revalidate after edits to enable navigation again.

For [Constraint Manager](https://www.altium.com/documentation/altium-designer/sch-pcb/constraint-manager) source cells, the local context clipboard preserves the numerical value through unit changes. A pasted value or removal only edits the selected cell in the draft. The PCB table has a separate local clipboard at whole micrometre precision for net and layer overrides. Clear the filter to show all rows. Saving source changes includes other pending manifest edits. Check the ECO before routing or evaluating new requirements.

A shared footprint pad identifies each conflicting pin on the placed part. One terminal may still use multiple distinct lands. When several diagnoses have the same drawing anchor, the highest severity supplies the visible squiggle and hover. The complete list remains available in Messages.

The source command checks minimum, preferred and maximum width together after resolving each field at the net, class and project levels, including fallback values in legacy projects. Removing a field exposes the inherited value to the same check. ECO validation evaluates the selected rows together against the existing PCB. An invalid subset leaves the original PCB intact even if the complete proposal would have been valid. Select the missing override or revise the limits and compare again.


## W09 · PCB checks and testpoint review

[Contract and Altium sources reviewed 2026-12-21](retro-12-checks.md). Tools → Design Rule Check has independent Batch and Online columns. Right-click a rule to change the displayed category. Used On follows applicable checks with configured limits. OK and Run accept these project session settings. Escape or Cancel discards the draft. Online is opt-in and recomputes selected supported findings after a project revision change, including undo. The grid identifies batch-only checks. Copperfold uses the same board analysis for both modes and filters the result. It does not run on transient pointer previews.

Create Violations controls batch panel entries and markers. Messages and the optional verification report retain the displayed findings. The limit applies to displayed batch results after scope filtering. A run for a class or rule is partial. A truncated or partial run leaves the previous whole batch available through the panel. Check the revision before navigating. Desktop filtering, caps and waivers never change release checks.

Create Report File writes a new read-only JSON snapshot with the extension `.edadrc` beside the project. The report tab preserves object labels and waiver reasons at generation time and links to objects only for the current revision. Latest DRC Messages switches back to the PCB and the most recent batch results. Projects lists generated reports for the session. Remove From Project can leave the file on disk or delete the unchanged generated file. Reopening a standalone file shows the saved snapshot without active links. This local report substitutes for Altium's report viewer.

Use PCB Rules and Violations for filtering, selection, zoom and mask options. The panel supports rule and class reruns and double-click details. On the PCB, right-click a violation or use Shift+V in Select mode. Jump centers the target. Highlight marks it temporarily until a canvas click. Shift+V still selects vias while routing.

Testpoint Manager accepts Ctrl and Shift selection and a filtered Listed scope. Changing the stage, face or filter clears selection. Face counts distinguish every assigned flag from valid and illegal assignments. Both-face totals separate missing mandatory sites from optional uncovered nets. Design → Testpoint Rules and the manager open the project source editor. Choose largest exposed land or prioritize pads or vias using the two-entry order, context menu or Shift+Up/Down. Edit Rule from a usage violation targets the applied net override when present. A concurrent style or usage change requires reloading the affected draft before applying either rule. Source edits take effect on the PCB through ECO. These priority choices, count overrides and explicit assembly access declarations are Copperfold equivalents. They do not reproduce every Altium fixture strategy.

Probe findings retain `DRC_TESTPOINT_ACCESS` or `DRC_TESTPOINT_USAGE` and add `probe_rule` for the applied stage and style or usage constraint. A prohibited assignment belongs to Usage. Other illegal assignments belong to Style. The waiver digest keeps the original stage and face information in the explanation and excludes the redundant field for compatibility.

### Contact at zero separation · 2026-12-22

[T06](retro-t06-readiness.md). A different-net touch remains an error even at zero required spacing. DRC_CLEARANCE and DRC_POLYGON_CLEARANCE identify the short and involved objects. The final pour boundary check allows half a native unit for overlay rounding. This diagnostic tolerance does not join separate nets. Online and batch selection and waivers are independent of raw checks.

### Connection Matrix and source correction · 2026-12-22

[X02](retro-x02-sources.md) · [Altium validation](https://www.altium.com/documentation/altium-designer/schematic/design-validation). Read across a row and down a named column. Hover shows the active mode. Right-click for bulk actions, defaults or inheritance. Accept with OK and run **Validate PCB Project**. For warnings alone, open **Panels → Messages**. Double-click an affected object to locate its sheet and connection. Correct the source and rerun.

Copperfold uses the batch result for its marker and hover. Altium also documents distinct online severity. Output × Open Collector appears as Error in the tutorial but inherits No Report here. Set Error explicitly to match that example. Hidden supply disagreement and visibility disagreement on a shared physical pin are independent findings. Review all contributing units. A correction to one may leave the other active.

For schematic messages, **Ctrl+Shift+F3** goes to the next displayed result and **Ctrl+Shift+F4** goes to the previous one. These [shortcuts](https://www.altium.com/documentation/altium-designer/shortcut-keys) follow the filtered list and wrap at either end in Copperfold. Run validation again after editing. Repeated instances keep their own markers and hover targets.


## Live antenna checks and poor contacts

[M03](011-m03.md) · [Public references and checks](../verification/011-m03.md) · 2026-12-23.

On an open PCB use **Tools → Design Rule Check**. Enable Online DRC and the Online box for **Manufacturing → Net Antennae**, then OK. The online worker refreshes on committed edits and history changes. It checks only antennas when that is the sole selected rule. Pending and failed results cannot certify a clean board. Batch has separate selection and reporting. Run or OK accepts the dialog settings for the session. Cancel discards the draft.

To investigate marginal contacts, use **Design → Rules** or **Design → Constraint Manager** according to project mode. In Electrical choose **Check for incomplete connections** under Un-Routed Net. Accept the PCB rules and save. This opt-in board value lives in `board.routing.planning.check_incomplete`. Agents read the current policy and preserve its other fields when submitting an edit. Run a batch with Electrical → Un-Routed Net checked. Disabling the interactive batch row does not disable the board setting for raw checks or output validation.

A disconnection and poor contact have separate identities, markers and waiver decisions. The latter tests existing contacts using center paths, nominal land shapes and actual poured coverage. It leaves nets, percentages, routing and plots unchanged. Inspect the indicated foil and contact, repair the geometry, and rerun. Keep the distinction between a zero-finding filtered report and the full release checks.
