# Copperfold workflow matrix for the first slice

**Status:** Draft evidence baseline  
**Reference checked:** Altium Designer documentation available 2026-11-30

This matrix tracks the first complete board journey. “Documented” means Altium's public documentation supports the reference action; it does **not** mean our application implements it. “Provisional” means the exact user experience is not established by the permitted sources. Implementation status records current code and repeatable evidence; “in progress” does not claim Altium experience parity. Live product/output comparison is outside the current [reference-use boundary](reference-provenance.md). Later Altium capabilities belong in additional rows when their slices are specified.

The [design-environment contract](design-environment.md#document-focus-selection-and-properties-acceptance) and [Power IO walkthrough](../verification/document-selection/README.md) cover document focus, selection, Properties and scoped saves on Linux.

| ID | Workflow | Altium evidence | First-slice target | Reference confidence | Implementation |
| --- | --- | --- | --- | --- | --- |
| W01 | Create local PCB project and add documents | [Project creation](https://www.altium.com/documentation/altium-designer/creating-projects-documents), [Open Project](https://www.altium.com/documentation/altium-designer/opening-projects-documents) | Local project, schematic and PCB documents, Projects tree, separate saves | Documented; dialog details provisional | Linux verified single-click tree focus, double-click open, tab close/reopen, Cancel, per-document Save and selective project close. The desktop supports one active project. [Scope and readback](../verification/document-selection/README.md) |
| W02 | Place and edit schematic components | [Schematic capture](https://www.altium.com/documentation/altium-designer/tutorial/capturing-schematic), [Components panel](https://www.altium.com/documentation/altium-designer/schematic/searching-placing-components), [schematic editing](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques), [document grids](https://www.altium.com/documentation/altium-designer/schematic/setting-up-document) | Components/Properties panels, designators, footprint binding, placement gestures | Documented; local-library panel behavior provisional | In progress: GUI placed, moved, bound, and deleted a fixture-library part; J1 footprint removal produced an ERC finding and restoring it cleared the finding. F1/U1 diagonal moves have right-angle wires; J3's four pin wires use separate lanes and return to the original path. The light sheet has a visible grid (lines or dots, see V1), grid toggle, and editable snap interval that survives save/reopen. J3 nudged one grid in the GUI; invalid net-changing drag rolls back its preview with a red proposal in code. Tested moves had clean ERC. General obstacle and branch reflow, full label editing, generic symbol art, floating panel overlap, mirroring, and complete Altium gestures remain open. |
| W03 | Wire pins and label nets | [Schematic capture](https://www.altium.com/documentation/altium-designer/tutorial/capturing-schematic), [circuit connectivity](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity), [schematic editing](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques) | Wire placement, corners, automatic T-junctions, manual cross-junctions, labels, cancel | Documented | In progress: GUI placed, selected, reshaped, and deleted a wire; pin snapping and connectivity have fixture tests. Default 90° wiring and three alternate modes are covered in [wire editing](#wire-editing--linux--2026-12-16). A selected J3 wire segment was dragged to a four-vertex orthogonal jog, passed ERC, and Undo restored two vertices. Vertex drags also keep orthogonal edges; sliding a rail carries perpendicular branch endpoints and their junctions. [Branched +5V rail](../verification/power-io-repair/README.md#drag-the-branched-5v-rail) Labels choose a less crowded display side without moving electrical hotspots. Wire-to-wire T junctions now display a derived dot and support click-to-finish. The desktop also verified naming, moving and reconnecting an existing label. Pin participation in automatic branch markers is verified below. Arbitrary branch reflow remains open. [TP6 revision](../verification/power-io-revision/README.md) |
| W04 | Validate schematic | [Project validation](https://www.altium.com/documentation/altium-designer/schematic/design-validation) | Supported ERC findings, Messages, object navigation | Documented; rule subset project-defined | In progress: GUI showed `ERC_MISSING_FOOTPRINT` when J1 was unbound and zero findings after rebinding; the Linux desktop also located and corrected a floating label through Messages and reran ERC. The supported ERC rules have project-level reporting modes. Broader rule coverage remains open. [Locate and correct](../verification/power-io-repair/README.md#locate-and-correct-a-check-finding) |
| W05 | Set schematic-side board constraints | [Constraint Manager](https://www.altium.com/documentation/altium-designer/sch-pcb/constraint-manager) | Table-style first-slice constraints, save and ECO transfer | Documented; first-slice table details provisional | In progress: separate Constraint Manager window, project rule editor, and ECO transfer to PCB effective rules; net-width table with source and applied values, scoped save, inheritance and dirty status verified. Separate constraint documents remain open |
| W06 | Review and apply Update PCB ECO | [PCB transfer](https://www.altium.com/documentation/altium-designer/tutorial/creating-configuring-pcb-document), [ECO dialog](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized) | Compare, inspect, enable, validate, execute valid rows, retain failed rows; stable IDs and stale-revision rejection | Documented for visible row behavior; agent revision rule project-specific | In progress: GUI showed 24 valid rows, validated and executed them, and refitted to 17 PCB parts/seven nets; a reopened proposal had zero rows. Partial execution now retains per-row results and a fresh comparison resolves skipped work. Split and merge on a routed board, copper impact review and repair are verified on Linux. The Check and Done columns, filtered errors, Messages, full report preview and bulk enable/disable were exercised on Linux. [Dialog evidence](../verification/net-split-merge/README.md#review-status-in-the-eco-dialog) · [W06-01](#w06-01) |
| W07 | Place PCB components | [Placement and routing](https://www.altium.com/documentation/altium-designer/tutorial/component-placement-routing-board) | Drag, rotate, snap, connection lines | Documented | In progress: GUI dragged J1 and F1 from the empty fixture; a separate routed golden fixture now opens with all 17 parts placed. Gate 4 subsequently placed all 17 footprints from ECO staging through canvas input, including rotation and a grid correction. PCB outlines now follow pad geometry rather than fixed screen boxes. Connected-track component dragging is verified on both routed Linux fixtures under [W07-01](#w07-01). |
| W08 | Route a two-layer PCB manually | [Placement and routing](https://www.altium.com/documentation/altium-designer/tutorial/component-placement-routing-board), [interactive routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) | Track/via preview and commit, layer choice, cancel, undo | Documented for core gestures; advanced route modes later | In progress: GUI committed and undid one VIN12 track. On the routed fixture, `L` switched an active route at J1's through-hole pad to bottom copper without a via; Cancel left no mutation. PCB preview/commit now defaults to Track 45, with Spacebar bend direction and Shift+Spacebar Track 90 selection. The fixture's 35 tracks and eight vias were created through shared-engine commands; every segment is 0/45/90 degrees and DRC is clean. Gate 4 subsequently completed all seven nets on the starter using GUI routing gestures. Active-layer pad snap, net width selection, visible clearance feedback and route undo were exercised. The catalog board now demonstrates same-layer push during a slide and during new routing. Linux verification covers [HugNPush slides and Walkaround route placement](#w08-02). See [W08-08](#w08-08) for straight Any Angle and routing sizes. [W08-09](#w08-09) covers through-via pushing. Arcs remain open. See [routing layer selection](#w08-06). |
| W09 | Run DRC and locate violations | [Board verification](https://www.altium.com/documentation/altium-designer/tutorial/verifying-board-design) | Supported DRC findings, Messages, report, navigation | Documented; rule subset project-defined | In progress: GUI located a finding on a partial board and reported zero violations on the reopened routed fixture. The Messages pane now names a completed clean check and its revision. Clearance and disconnected-branch regressions check exact object IDs and successful repair. [Gate 5 faults](../verification/gate5-power-io/README.md#faults-and-recovery) Messages retains separate ERC and DRC results. The Linux desktop verified zooming from the schematic to an undersized bottom track, inspecting both pads of an open GND connection and rerunning after correction. The dedicated PCB Rules and Violations panel now locates grouped findings. Configurable violation masking remains open. [Diagnostic workflow](../verification/power-io-repair/README.md#locate-and-correct-a-check-finding) |
| W10 | Configure and generate fabrication outputs | [Output tutorial](https://www.altium.com/documentation/altium-designer/tutorial/output-documentation-project-release), [OutJob editor](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs) | OutJob, Gerber, NC Drill, DRC report, revision manifest | Documented for Altium OutJob; revision manifest project-specific | Verified on the Linux Power IO fixture. Desktop, CLI and MCP produced ten byte-identical files from one checked revision. Independent CAM decoding matched every layer and both drill files at 0.001 mm. Physical fabrication remains open. [Gate 5 evidence](../verification/gate5-power-io/README.md) |
| W14 | Inspect a dense PCB by layer and net | [PCB view](https://www.altium.com/documentation/altium-designer/pcb), [connectivity](https://www.altium.com/documentation/altium-designer/pcb/understanding-connectivity), [pads and vias](https://www.altium.com/documentation/altium-designer/pcb/pads-vias) | View Configuration, copper visibility, connection lines, net highlight, visible vias | Documented for controls; visual defaults provisional | In progress: GUI showed top/bottom copper, switched to bottom-only, dimmed nonselected nets, and drew via rings and drill holes on the routed fixture. [Overlay drawing order](#w14-03) is verified on Linux. Linux evidence covers [layer tabs and Single Layer Mode](#w14-01) and [overlapping-object selection](#w14-02). Named copper/mask/paste sets, net dimming and previous-view restoration have [Linux evidence](../verification/paired-editors/README.md). 3D and per-layer transparency remain open. |
| W11 | Arrange supported panels | [Panels](https://www.altium.com/documentation/altium-designer/working-with-panels), [project documents](https://www.altium.com/documentation/altium-designer/managing-project-documents) | Docked, pop-out, floating, tab grouping | Documented; exact default arrangement provisional | Left and right bottom-tab groups, independent pinning, vertical edge tabs, hover/click pop-outs and dock widths verified on Linux. Save, recall, default restoration and restart of a named layout have Linux evidence. Dragging tabs between the two docks, reordering and restoring the split have [Linux evidence](../verification/paired-editors/README.md). [Nested groups and native floating windows](../verification/retro-03-panels.md) exercised under KWin. Multi-monitor behavior remains open. [Workspace evidence](../verification/panel-workspace/README.md) |
| W12 | Agent edits visible or background project | [Project design](../designs/altium-eda-application.md) | Same engine and revision-checked MCP commands | [AD MCP](https://www.altium.com/documentation/altium-developer-center/altium-designer/mcp?version=1) compares open designs. Background ownership and revision guards are Copperfold-specific. [R14, 2026-12-21](retro-14-session.md) | In progress: attached MCP designator and value edits appeared in the isolated visible desktop; stale revision replay was rejected. Selected Properties now refreshes untouched draft fields and warns on concurrent same-field edits; broader actor/status presentation remains open. [R14 Linux](../verification/retro-14-session.md) exercised 105 original MCP calls in both modes, failed recovery with disconnected launcher, stale comparison and refreshed transfer. |
| W13 | Undo a committed agent edit in a visible project | [Project design](../designs/altium-eda-application.md), [shared command contract](commands.md) | One project-wide transaction history; undo the current tip by ID, with the action's origin shown | [Editor shortcuts and Quick Access, 2026-12-21](retro-14-session.md). Cross-client transaction identity is Copperfold-specific. | In progress: desktop Undo visibly restored J1 after an attached MCP edit; the desktop now identifies the action and originating adapter for both undo and redo. [R14 Linux](../verification/retro-14-session.md) checked attributed Quick Access, Edit and canvas shortcuts, focused draft undo across conflicts, and retained-board restore through attached DRC. |

For each implemented row, record the tested build, platform, fixture, observed result, and any departure in a dated evidence entry. A departure must state its impact on the Altium user's task. [Desktop workflow specification](ui.md)

## Parity gap backlog

Give each newly identified interaction gap a stable ID under its workflow. Record what a user can do today, what the Altium reference says, and how to verify the change on a project fixture. Use **Open** until a milestone picks up the ID, **Scheduled** when the plan names it, **Implemented** when the change lands, and **Verified** when the entry links its acceptance evidence. Deferred items keep their IDs.

### W02-01

**Orient a placed schematic component** · **Verified on Linux**, 2026-12-04. Linux verification covers R2 placement and orientation, U2 horizontal and vertical flips, rotation of a selected part, exact reversal and native save/reopen. [Desktop evidence](../verification/schematic-editing/README.md)

Initial reference review, 2026-12-04. Before this milestone Copperfold rotated a component during placement or a mouse drag. The desktop lacked idle-selection rotation and mirroring. Altium documents both rotation directions, horizontal and vertical flips while a component is on the cursor, and a Mirrored setting in component Properties. Its shortcut table lists Space and Shift+Space for selected objects as well. The general editing article reverses the roles of Space and Ctrl+Space during electrical drag relative to the shortcut table. Copperfold targets the schematic shortcut table because it names the electrical-drag context and the capture tutorial independently confirms Space rotates a dragged component. Space rotates 90° counterclockwise, Shift+Space rotates 90° clockwise, and Ctrl+Space changes the wiring mode for attached wires during electrical drag. [Capture tutorial](https://www.altium.com/documentation/altium-designer/tutorial/capturing-schematic) · [Placed components](https://www.altium.com/documentation/altium-designer/schematic/placed-components) · [Shortcut table](https://www.altium.com/documentation/altium-designer/shortcut-keys/schematic-editors) · [Movement commands](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques)

### W03-01

**Choose whether wires follow a component** · **Verified on Linux**, 2026-12-04. Linux verification compared connected Drag with plain Move on the same J3 and target. Drag kept the PCB comparison empty. Move left the wires fixed and produced four ECO rows. The local orthogonal reflow can reject congested edits. [Desktop evidence](../verification/schematic-editing/README.md)

Initial reference review, 2026-12-04. Copperfold’s original schematic component drag attempted to preserve pin connectivity. Altium also offers a plain Move that leaves the wiring in place. Edit » Move exposes both commands, the Always Drag preference governs the mouse gesture, and Ctrl temporarily reverses that choice. [Altium placement and editing techniques](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques)

### W02-02

**Rearrange and reuse a wired selection** · **Verified on Linux**, 2026-12-04. Linux verification exercised a four-object R1/D2 branch, boundary wire stretching, a numeric offset, clipboard cancel, paste, Undo/Redo and reopen. Cross-project paste and configurable clipboard anchoring remain open. [Desktop evidence](../verification/schematic-editing/README.md)

Initial reference review, 2026-12-04. The prior desktop supported component alignment and distribution, single-component nudging and edits to selected wire segments. Altium also exposes Move Selection, Drag Selection, numeric offsets, rotation and clipboard operations on a selection. [Altium placement and editing techniques](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques)

### W03-02

**Refactor routed Power IO into parent and child schematics** · **Verified on Linux**, 2026-12-04. W01–W04 and W06 share a two-document regression. The desktop transferred U2 and TP4, followed IO_IN from J3 to U2 and its PCB pad, repaired a deliberately mismatched port, and reopened with zero ERC findings and an empty ECO. [Desktop evidence and fixture](../verification/hierarchical-power-io/README.md)

**Edit the hierarchy of routed Power IO** · **Verified on Linux**, 2026-12-05. Moved and resized the parent symbol, moved IO_OUT to its right edge, dragged the connected IO_IN port and refactored TP4 from child to parent by cursor placement. Navigator and PCB cross-probing still reached U2 pad 2. Both directions of single-terminal creation were exercised in the synchronization window. Reopening the saved project produced zero ERC findings and zero ECO rows with a byte-identical PCB. The three-sheet sibling transfer and linked save group are covered by an engine regression. [Evidence](../verification/hierarchical-power-io/README.md#edit-the-two-sheet-project)

**Open extensions.** Bulk interface synchronization, sheet-symbol rotation and mirroring, editable port dimensions, harnesses, indexed Repeat channels and configurable net-identifier scope remain open. Verify the desktop sibling transfer, nested hierarchies, and the Windows and macOS gestures. Separate local nets sharing a PCB name need distinct names for ECO transfer until qualified PCB naming is supported. Verify those cases on additional fixtures. [Altium multi-sheet workflows](https://www.altium.com/documentation/altium-designer/schematic/multi-sheet-hierarchical-designs)

### W03-03

**Explicit multi-channel sheets · Linux · 2026-12-13.** Public references reviewed on that date. [Altium channel views and naming](https://www.altium.com/documentation/altium-designer/schematic/creating-multi-channel-design) and [sheet symbol placement](https://www.altium.com/documentation/altium-designer/schematic/multi-sheet-hierarchical-designs).

**Design result.** On an isolated X11 copy of `power_io_hierarchical`, added IO2 referencing IO.edasch. Save All and reopen preserved two parent symbols and one child. With entries left unwired, the ECO added two components and four independent nets. All six rows passed and executed. Saving and comparing again showed synchronization. The automated five-channel test in [hierarchical_sheet.rs](../../crates/eda-engine/tests/hierarchical_sheet.rs) connects the two supplies through parent stubs, checks separate inputs, unchanged original tracks and placements, five comments after one source edit, native reopen and an empty follow-up ECO. Undo, redo, navigation, invalid nesting and split package rejection have regression coverage.

**Interaction.** Exercised Design → Create Sheet Symbol From Sheet, chose IO.edasch and canceled the preview with Escape. Repeated via blank canvas → Sheet Actions, accepted IO2, clicked to place and used Save All. Opened IO.edasch, switched between Editor and IO2, inspected the suffixed designators and net labels and ran Update PCB Document → Validate Changes → Execute Changes. After reopening, Ctrl+click followed IO2’s IO_IN entry to the compiled tab and its port back to IO2. Right-click preview cancellation, symbol-body navigation, per-instance synchronization and Navigator jumps remain unverified in the desktop. Windows and macOS untested.

**Open.** Support interactive physical annotation beyond imported channel references, nested channels, indexed Repeat bus fan-out, PCB rooms and layout replication. Copperfold retains unsuffixed original names and limits repeated sources to siblings on one parent. The compiled canvas is read-only. Full physical cross-probing, channel-specific assembly variants and error navigation remain incomplete.

### W03-04

**Schematic buses S1–S8 · Linux · 2026-12-17.** Public [Altium bus reference](https://www.altium.com/documentation/altium-designer/schematic/buses-signal-harnesses) reviewed on that date. [Contract and remaining differences](schematic-buses.md).

**Design result.** The disposable `bus_reference --hierarchical` example has two sheets, one D[0..3] interface and two connectors. Native save/reopen preserves geometry and four two-pin nets. The engine tests verify a fresh ECO with just four scalar nets, empty comparison after application, four routed connections and clean reopened DRC. Covered shared entry points, bare-wire shorts, crossings, global scope, range/order errors, connected movement, clipboard identity and deletion. The importer test exercises an inline KiCad drawing with reversed entry and branch junction. The stdio smoke test creates and edits a trunk on a Power IO copy.

**Interaction.** Isolated X11 desktop, debug build. Place → Bus, first click, Enter at the far end, Esc twice, select and drag, inspect 500 µm and color in Properties. Right-click → Place → Bus Entry, Space, X, Y, click and right-click. Save All. Session ERC showed the expected missing range and incomplete entry at revision 3. Ctrl+Z, select trunk, Delete, Save All and reopen Receiver. ERC was clear at revision 5. A second run used the Active Bar wiring menu, right-click finish, Place → Net Label, Tab, Q[0..7], Resume Placement and a click on the trunk. The range prompt targeted the bus. Double-click opened Properties with eight signals. The saved range was present and a fresh CLI session returned clean ERC. Alternate corner and orientation gestures, graphical hierarchy creation and interactive PCB routing on this fixture remain unverified. No Windows, macOS or live reference run.

**Bus drag and demonstration projects · Linux X11 · 2026-12-17.** See [references and contract](schematic-buses.md). The default generator now builds a single-sheet example. The two-sheet case is separately selectable.

- **Design result.** Generated fresh projects. Engine regressions check visible lead geometry, four independent two-pin nets, connector and trunk return drags, five successive sheet placements with save/reopen, the original vertical trunk, and an older extension chain ending at a tee. No existing projects are rewritten.
- **Interaction.** On disposable desktop copies, zoomed with Page Up and dragged Receiver by its body five times. The fifth drop left one bend. In the single-sheet example checked visible numbered connector leads, paired diagonal entries and range label. Dragged J1, J2 and the trunk. Ctrl+S, close and CLI reopen on both produced empty ERC and ECO. Large vertical offsets can still cause avoidable scalar crossings. No claim of automatic repair of old loops or general segment editing. Context alternatives and other platforms unverified for this pass.

**Parallel wire drag · Linux X11 · 2026-12-17.** [Interaction reference and spacing policy](ui.md#parallel-leads-during-connected-drag--2026-12-17).

- **Design result.** Engine tests moved J1 and J2 separately through small offsets, one native unit below pitch, exact pitch, larger offsets, reversal and alignment. Checked uniform bend spacing, order, original straight paths, fixed labels and bus entries, and clean ERC. Five vertical ordinary wires drawn in alternate directions also kept ordered bends. Power IO J3 label-clearance and grid regressions passed.
- **Interaction.** On a disposable single-sheet Bus Demo, zoomed with Page Up, dragged both connector bodies down near one pitch, then back past alignment. Both sides showed separate, evenly spaced turns in opposite order after reversal. Ctrl+S and CLI reopen yielded clean ERC and no ECO changes. This addresses the earlier scalar crossings for aligned parallel groups. Constrained paths that cannot share a corridor still use individual routing. Alternate move commands, other platforms and a live Altium comparison remain unverified.

**Realigning labeled wires · Linux X11 · 2026-12-17.** [References and label policy](ui.md#labels-during-connected-drag--2026-12-17).

- **Design result.** On a disposable single-sheet Bus Demo, saved with Ctrl+S and reopened via CLI. ERC and ECO were empty. Engine regressions cover both connector sides with a reopen between drags, ordinary port leads, a branch, ground and undo/redo.
- **Interaction.** Zoomed with Page Up, dragged J1 upward by eight grid steps, then dragged the vertical bus by the same amount. D0–D3 followed four straight left leads, with separate bends on the right. Ordinary port drags were tested in the engine only. Alternate menu and keyboard entry and exact Altium behavior remain unverified.

**Continuous label movement · Linux X11 · 2026-12-17.** [Public references and interpretation](ui.md#labels-during-connected-drag--2026-12-17).

- **Design result.** Reopened a disposable Bus Demo via CLI after saving past alignment. ERC and ECO were empty. Engine tests step the trunk through eleven offsets, check all eight lead paths and labels, slide both legs of a labeled corner in both wire directions, drag the vertex and collapse a port lead. Branch and ground anchors stay in place.
- **Interaction.** Used Page Up, dragged J1 down eight grid steps, then dragged the bus halfway, level and beyond. The left leads showed a single staggered set of turns, straightened and reversed cleanly. Saved with Ctrl+S. Direct corner gestures were checked in the engine only. Alternate entry points and exact Altium behavior remain unverified.

**Whole-wire bus member drag · Linux X11 · 2026-12-17.** [Reference and policy](connected-drag.md#whole-wire-drag--2026-12-17).

- **Design result.** Engine tests translated straight and six-vertex D0 wires, preserved four nets and clean ERC/ECO after reopen, and rejected a drop onto D1 without mutation.
- **Interaction.** On a disposable Bus Demo, reproduced the false red warning by dragging unselected D0 upward. After the fix the same drop held with two extensions and its label. Exercised Ctrl+Z, Ctrl+Y, slid D1 along its axis, saved and reopened via CLI with no ERC or ECO findings. Alternate entry points and direct comparison remain unverified.

### W06-01

**Split and merge a routed net** · **Verified on Linux**, 2026-12-04.

On Power IO, the desktop split TP4-1 and U2-2 from the J3-3 input, identified two bridging tracks, executed and undid the ECO, located the DRC finding and routed the repair. A second schematic edit merged the branches. The repaired track survived the merge, J3 was reconnected, and the reopened board produced an empty comparison and clean checks. Independent readback matched both fabrication sets. An additional TP6 case exercised a skipped prerequisite and an alternate retained identity. The [label edit and close check](../verification/net-split-merge/README.md#committing-the-placed-label-name) verified that finishing Net Name dirties the sheet and saving through window close retains the split. Ambiguous many-to-many regrouping, configurable match thresholds and Windows/macOS gesture verification remain open. [Walkthrough](../verification/net-split-merge/README.md) · [Public Altium synchronization reference](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized)

### W07-01

**Drag a routed PCB component with connected tracks** · **Verified on Linux**, 2026-12-02.

Originally, moving D1 on the [catalog Power IO board](../../fixtures/catalog_power_io/design.edaproj) left both traces behind. The desktop now offers Connected Tracks and plain Move. Altium provides a basic Move operation and a Drag operation with **Comp Drag → Connected Tracks**. The latter carries attached copper with the component. [Altium movement commands, checked 2026-12-02](https://www.altium.com/documentation/altium-designer/pcb/placement-editing-techniques)

To verify, drag D1 in Connected Tracks mode to a clear location on a copy of the fixture. Both tracks should follow their pads during the preview, keep their far ends attached, and pass DRC after placement and save/reopen. Cancel should preserve the initial geometry, and one undo should restore the component and both tracks. Exercise plain Move separately to confirm that leaving copper in place is still available.

The verification run covered the visible preview, both placement modes, cancel, blocked placement, undo, save/reopen, and independent checks of the relocated pads, drill hits and copper paths. A second board covered a capacitor attached to existing via routing. [W07-01 evidence](../verification/connected-component-drag/README.md)

### W07-02

**Place by footprint origin or pad center and retain the pad entry** · **Verified on Linux**, 2026-12-02.

In the catalog fixture, dragging D1 and then R1 to the same row formerly left a detour through the old row. R1's terminal also retained the 0.10 mm difference between its old and replacement land centers. The repeated desktop gesture now produces one horizontal copper segment between the exact centers. A separate Smart Component Snap drag picked up R1.2 and landed its center on a grid intersection with the footprint origin off-grid. The reference describes placement by origin or pad and protection of centered entries. The exact bend choices in these examples were verified only in this application. [Altium placement tools](https://www.altium.com/documentation/altium-designer/pcb/placing-components/advanced-tools) · [Verification](../verification/connected-component-drag/README.md#pad-pickup-and-entry)

### W08-01

**Slide a trace through the line between its pads** · **Verified on Linux**, 2026-12-02.

On the catalog board with Push Obstacles enabled, the desktop dragged the D1–R1 segment down four 0.5 mm grid steps, released it, then dragged it directly to one step above the original pad row. Session readback found two reversed 45° shoulders and both original endpoints. Returning to the pad row restored the exact original straight track. Undo restored the upper bend pair. The other three tracks matched the original throughout and DRC returned zero findings. Regression tests cover repeated crossings in both push modes and all eight directed track orientations. Altium documents lengthening and shortening adjacent segments during sliding. [Linux desktop after crossing](../verification/catalog-power-io/slide-across-pad-row.png) · [Altium interactive sliding, checked 2026-12-02](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive)

### W08-02

**HugNPush around fixed pads and Walkaround for new routes** · Verified on both Linux Power IO fixtures, 2026-12-04.

On the catalog board, drag the J1–J2 +5V rail downward between D1 and R1. HugNPush leaves the pad entries attached and moves the middle of the rail past D1, displacing LED_A as needed. Dragging directly into D1-C marks the obstruction and holds the last legal preview. The straight rail returned to its original two vertices when re-grabbed and dragged back through the pad row. On routed Power IO, a LED_A slide displaced GND, Walkaround reconnected D2 to R1 without moving other tracks, and switching modes during VIN_FUSED placement allowed a GND track to move. Undo, redo, save/reopen, DRC and independent CAM readback exercised the results. [Desktop evidence and limits](../verification/routing-obstacles/README.md) · [Altium interactive sliding and routing, checked 2026-12-04](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive)

### W08-03

**Revise a routed board by adding a branch** · **Verified on Linux**, 2026-12-02. The original Power IO board gained TP6 on IO_IN through W02–W04 capture and validation, W06–W09 PCB synchronization, placement, routing and verification, and W10 fabrication. The saved board retained every original placement and track. [Desktop journey and CAM results](../verification/power-io-revision/README.md)

The routed editing continuation is verified in W08-04. The Linux desktop subsequently replaced an open GND connection from a track interior to an existing via. Undo reopened the gap and redo/save/reopen retained the clean repair. [Power IO repair](../verification/power-io-repair/README.md)

### W08-04

**Edit an existing branch and a layer transition** · **Verified on Linux**, 2026-12-02. On the TP6 revision the desktop slid the IO_IN trunk, moved the three-arm junction, relocated the test point and moved a GND via with both attached copper layers. Each successful edit passed undo/redo and DRC. The reopened board preserved unrelated copper and the regenerated drill file moved exactly one hit. [GUI, native and CAM evidence](../verification/routed-copper-edits/README.md) · [Altium interactive sliding and via dragging](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive)

The supported junction and via drags reshape nearby connected track segments. A clearance conflict or a connection that these bends cannot retain blocks the edit. See [W08-09](#w08-09) for subsequent track pushing. Neighbor gloss controls, coincident-via movement and full HugNPush detour behavior during node drags remain open.

### W08-05

**Shrink a 45° chamfer to its limit** · **Verified on Linux**, 2026-12-02. On the routed Power IO fixture, dragging the +5V diagonal between U2 and J3 down and left previously produced seven vertices, including two new diagonals of the opposite slope. Repeating the pointer gesture with Push Obstacles enabled held a single 0.25 mm setback on the 0.50 mm track. With **Allow 90° slide corners** enabled, the vertical and horizontal legs met at (38.05, 7.00) mm. Only that track changed, DRC was clean in both modes, undo restored the original, and reversing the pointer to the starting point before release preserved the original copper. The fixture regression also covers push disabled, positions on either side of the limit, and large pointer overshoot. Altium's configurable miter ratio remains open. [Power IO board](../../fixtures/power_io_routed/power_io.edaproj) · [Altium interactive routing, checked 2026-12-02](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive)

**Slide a short segment in any supported orientation** · **Verified on Linux**, 2026-12-02. On Power IO, dragging the J2–U2 vertical left and the R1–U2 diagonal up and left used to insert two extra bends. With the default setting both now hold a single chamfer. With **Allow 90° slide corners**, J2–U2's two diagonals meet at one vertex and R1–U2's vertical pad entry meets the horizontal trace. Session readback confirmed that only the selected track changed, DRC was clean, undo/redo restored each result, and reversing the drag before release restored the original track. Engine regressions exercise every directed octilinear orientation, both drag sides, zero to two attached legs, push on/off, overshoot and half-grid intersections. [Regression tests](../../crates/eda-engine/tests/slide_corners.rs) · [Altium interactive sliding, checked 2026-12-02](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive)

### W08-06

**Choose the routing layer and change sides** · **Verified on Linux for pad starts**, 2026-12-02. With Bottom active, clicking U2’s top-only +5V pad started the route on Top. At J1’s through-hole VIN12 pad, `L` changed the initial layer without inserting a via. After the first segment, `Ctrl+L` selected Top and completing the route produced one Bottom track, one Top track and one via. DRC returned zero findings. Numpad `*` also switched the preview layer. A visible track or via now supplies the start net and layer. The Power IO repair exercised a bottom-track start and via finish. [Fixture check](../verification/power-io-repair/README.md) [Linux walkthrough](../verification/panel-workspace/README.md) · [Altium interactive routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) · [PCB shortcuts](https://www.altium.com/documentation/altium-designer/shortcut-keys/pcb-editors)

### W08-07

**Chamfer a committed square corner** · **Verified on Linux**, 2026-12-02. The U2–J3 chamfer collapsed to a square with Allow 90° slide corners enabled. After Save All and a desktop restart, dragging the square vertex inward produced a fresh chamfer. Session readback showed one edited track, and DRC was clean. Undo and Redo restored each shape. Deform is the supported square-vertex action. Altium’s other vertex actions remain open. [Linux walkthrough](../verification/panel-workspace/README.md) · [Geometry regression](../../crates/eda-engine/tests/slide_corners.rs) · [Altium interactive sliding](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive)

### W08-08

**Change size and direction while routing** · Linux, 2026-12-16. Sources reviewed on that date include [Interactive Routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) and [PCB shortcuts](https://www.altium.com/documentation/altium-designer/shortcut-keys/pcb-editors).

- **Design result.** On a disposable routed Power IO board, deleting J1’s GND track produced one DRC finding. Routing to the existing GND via gave two Top tracks at 0.50 and 0.25 mm, one Bottom track at 0.30 mm and one 0.80/0.40 mm through via. The unchanged draft had 34 tracks and eight vias. Completion produced 37 and nine with clean DRC. Undo restored the exact open board. Redo, Save and desktop reopen preserved the copper IDs and geometry. Gerbonara 1.6.3 matched the subsequent CLI export to native geometry within 0.001 mm, including 104 top and 30 bottom copper objects and 20 plated holes.
- **Interaction.** Exercised Ctrl+W, pad click, Shift+Space twice for Any Angle, Shift+W at successive waypoints, Shift+V, keypad * at the last width change, colored preview, via snap and click, Esc, Ctrl+Z/Y and Ctrl+S. A separate draft exercised 4, Backspace and dismissing the picker with Esc. Alternate menu, context menu and Properties paths remain unverified in this run. Straight manual sections only. Automatic neck-down, curved modes and persistent favorites remain open. No live Altium comparison.

### W08-09

**Push a via or drag it into a trace** · Linux, 2026-12-16. [Interactive routing, sliding and via dragging](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) reviewed that day.

- **Design result.** On a routed Power IO copy, sliding LED_A down 1 mm changed the LED trace, a GND through via and a GND track on each layer. DRC stayed clean with 35 tracks and eight vias. Undo produced identical original copper. Redo, Save and reopen retained all four edits. Gerbonara matched six Gerbers and 19 plated holes from the CLI export to within 0.001 mm. A fresh copy exercised the reverse drag by moving the via toward LED_A. The LED trace moved and both GND arms remained attached. DRC, Undo, Redo and Save passed. Engine tests also cover route placement, a dragged tee, a protected testpoint and a hidden bottom obstacle that prevents the move.
- **Interaction.** With Push Obstacles active, dragging the horizontal LED_A segment toward the via stopped without editing. Clicked the track, enabled Allow Via Pushing in Properties and repeated the drag successfully. Direct via pickup worked at the drill center. Checked Ctrl+Z, Ctrl+Y and Ctrl+S. No separate menu needed. Tab while dragging, context menu, Esc, and HugNPush with this option remain unverified in the desktop. No live Altium comparison.

### W08-10

**Start from a connection line or an existing track** · Linux, 2026-12-16. [Altium Interactive Routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) reviewed that day.

- **Design result.** Removed VIN12 on a Power IO copy. Clicking the open line and swapping the start produced no board edit. Completing from F1 to J1 restored one 0.50 mm track with no DRC findings. Undo restored the exact open board. Redo, Save and reopen preserved the track. On a separately unrouted GND net, cycling and reversing left the 17 unrelated tracks intact. Ctrl+click by TP3 completed D1 to the chosen C1 pad. Undo restored the open net and the following undo restored the routed board.
- **Interaction.** Exercised Ctrl+W and Route → Interactive Routing, hover and click on visible lines, 7, 9, yellow start and green target rings, guide, click and Ctrl+click completion, Esc and Ctrl+Z/Y/S. With Pickup From Existing Routes checked, a 0.50 mm trace overrode a 0.75 mm choice. Esc and pad pickup restored 0.75 mm. Alternate context-menu and Shift+F1 paths remain unverified. Tests check screen tolerance, hidden nets, branch cycling and waypoint protection.

### W08-11

**Rejoin a routed net without losing intended parallel copper** · Linux, 2026-12-16. [Altium Interactive Routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) reviewed that day.

- **Design result.** Replaced the straight VIN12 connection from J1 to F1 on routed Power IO with two exact 45° legs. The committed board had 35 tracks, eight vias and clean DRC. Undo restored the original IDs and geometry. Redo, Save and desktop reopen kept the replacement. Gerbonara matched six exported Gerbers and 19 plated drill hits within 0.001 mm. Keeping the old path gave 36 tracks and clean DRC. Reopened per-net protection retained both paths. Attached MCP toggled protection twice without changing any copper. Automated tests cover two interior cuts, reverse traversal across records, a branch, prior parallel paths, via and testpoint handling, protection through a net split and merge, undo and native round trips.
- **Interaction.** Used Ctrl+W, clicked J1, placed a waypoint and hovered F1. Shift+D alternately displayed and removed the bypassed trace in preview. Clicking F1 committed the displayed result. Tested Esc after completion, Undo, Redo, Save and PCB → Nets → right-click VIN12 → Preserve Loops. The checkbox on the selected net cleared protection. Changing via-loop policy in Properties remains unverified on desktop. No claim for automatic antenna trimming or ambiguous overlaps.

### W08-12

**Lock PCB tracks and vias** · Linux, 2026-12-16. [PCB placement and editing techniques](https://www.altium.com/documentation/altium-designer/pcb/placement-editing-techniques) and [PCB editor preferences](https://www.altium.com/documentation/altium-designer/preferences/pcb-editor), public documentation only.

- **Design result.** Saved a locked GND via on a routed Power IO copy. Reopening preserved all 35 tracks, eight vias and the lock. With Allow Via Pushing enabled the LED_A slide stopped at the via with no dirty document. Unlock and a 0.5 mm via drag changed the two GND arms and neighboring LED_A track with clean DRC. Two undos restored the exact reopened copper and clean document status. Mixed track and via lock/unlock also passed via attached MCP. Regression tests cover either locked arm, partial selection errors, width, unroute and delete rollback, automatic loop cleanup, undo/redo, KiCad import and native round trip.
- **Interaction.** Right-clicked the via and chose Via Locked, tried a direct drag and dismissed the confirmation with Esc. After reopening, the blocked track slide reported “Clearance to locked via”. Used Unlock then dragged again. Locked LED_A from Properties, used Edit → Select → All Locked to collect one track and one via, then cleared both in Properties. The Track Locked context entry and Cancel button were not separately exercised. No shortcut was assigned. Locks still allow selection and require a new drag after confirmation. Component locks and global selection protection remain open.

### W08-13

**Remove Net Antennas while routing** · Linux, 2026-12-16. [Interactive Routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive), public documentation.

- **Design result.** Added a 2 mm free stub to J1 on a disposable routed Power IO board via MCP. Rerouting VIN12 to F1 with cleanup replaced the straight section and stub with one two-segment track. The other 34 tracks and eight vias were unchanged. Undo restored all 36 originals. Redo, save and reopen reproduced the cleaned board with zero DRC findings. Independent Gerbonara readback matched six Gerbers and 19 plated holes at 0.001 mm. Tests cover multi-record arms, locks, via endpoints, branches, distant stubs, per-net protection and possible pour contacts.
- **Interaction.** Ctrl+W, click J1, click a waypoint, hover F1. The stub stayed visible until Remove Net Antennas was enabled in Interactive Routing Properties. Esc canceled the preview, preserving all geometry and the clean document. Repeating and clicking F1 committed both changes. No separate menu, shortcut or context command for automatic trimming. Cleanup is opt-in and limited to the picked ends. Intermediate crossings remain unverified.

### W08-14

**Clean stacked segments and clear routing by net or board** · Linux, 2026-12-16. [Interactive Routing, Cleaning and Clearing the Routes](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive), public documentation.

- **Design result.** Added a reversed VIN12 duplicate on a routed Power IO copy. Clean Single Nets restored the exact original 35 tracks and eight vias. Undo restored the duplicate. Clean All Nets removed it and a pre-existing reversed pair’s redundant 0.25 mm GND segment. Saved and reopened 34 tracks and eight vias with clean DRC. Gerbonara matched six Gerbers and 19 plated holes at 0.001 mm. Un-Route All with one GND via locked left just that via with Keep Locked and no tracks or vias with Include Locked. Both produced seven open nets. Undo restored the exact copper and lock in both cases. Attached MCP verified cleanup and the two lock policies. On a separate pass, locked the later via of a stacked pair and ran Route → Review Duplicate Vias → Remove Duplicates. Both redundant vias were removed. Six remained including the locked copy. DRC stayed clean, tracks were identical and undo restored all eight vias. Tests also cover partial records, property differences, lock precedence, empty cleanup and stale edits.
- **Interaction.** Design → Netlist → Clean Single Nets highlighted VIN12 and counted one stacked segment. Enter applied it and Esc exited. Ran Clean All Nets from the same menu. Route → Un-Route → All opened the locked copper choice. Tested Esc, Keep Locked and Include Locked. Route → Un-Route → Net, a blank click, typing `vin12` and Enter removed only that track. Ctrl+Z restored it. Direct net hover with Enter, the `?` filter and alternate context entries were not exercised. See W08-15 for connection and component prompts. Room scope remains open.

### W08-15

**Un-route a component to the next pads** · Linux, 2026-12-16. [Interactive Routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive), public documentation.

- **Design result.** On a routed Power IO copy, un-routing F1 removed three tracks and left two open nets. Keeping locked VIN12 removed only the other two tracks. Save/reopen and attached MCP reproduced the results. Un-routing U1 removed four tracks, including the last bend into C1, and left three open nets with all eight vias unchanged. Undo restored the exact 35 original tracks, all vias and zero DRC findings. Tests cover all 17 fixture components individually, preserving unrelated nets and exact undo, plus a pad inside one track, a through-via branch, locked objects and the final bend into a land.
- **Interaction.** Route → Un-Route → Component highlighted the paths on hover. Click and Enter worked. Esc exited. Right-click F1 → Component Actions → Unroute Component and the blank-click designator chooser with `f1` reached the same scope. Keep Locked preserved VIN12. Un-Route → Connection on the protected trace offered Include Locked and undo restored its lock. The `?` chooser and room operations were not exercised. Midspan overlaps without an explicit junction remain limited.

### W08-16

**Bridge a connection with fixed copper** · Linux X11 on isolated Xvfb, 2026-12-16. [Altium fills and regions](https://www.altium.com/documentation/altium-designer/defining-managing-copper-areas) and [Copperfold scope](fixed-copper.md). Public documentation only.

- **Design result.** Removed the J1–F1 track from a routed Power IO copy. A 5 × 1 mm top fill adopted VIN12 and closed the airwire. Shortening the fill reopened the net and produced DRC_UNROUTED. Undo restored it, Redo reopened it. A six-vertex concave region in place of the fill restored clean DRC. After Save All and reopening, the complete PCB readback was identical. A further test placed two isolated GND fills on the bottom. DRC reported three groups, then two after connecting the fills, then no violations after routing to J1.2. The final reopened board with four fills and two regions matched Gerbonara 1.6.3 at 0.001 mm across six Gerbers and 19 plated holes. Engine tests cover bridging through a pour, same-layer chains, dead ends, ambiguous adoption, explicit shorts, near misses and a blocked pushed route. Real stdio MCP exercised creation, replacement and removal.
- **Interaction.** Used Place → Fill with click and Enter, right-click → Place → Solid Region with right-click completion, both Active Bar buttons and P then F/R. Exercised Tab pause, Esc, repeat placement, Backspace, selection, Delete, Ctrl+Z/Y, handle resize, move, Ctrl+drag copy, layer change, lock and blocked Delete. A midpoint drag added a region vertex. A self-crossing drag preserved the PCB. Also opened Solid Region from the main menu, placed a fill from the context menu and used L, Tab and the explicit GND choice during repeated fill placement. Interactive Routing picked up copper inside a fill. The direct path to J1.2 was blocked by J1.1. Two waypoints around it completed the route. Numeric vertex changes, 3D appearance, other platforms and exact shortcut parity remain unverified.

- **V05 result.** Power IO VIN12 fill and concave bridge, shortened open, rotated resize and mirrored region checked against native geometry and plotted metal.
- **V05 interaction.** Properties 30°, rotation handle, Assign Net pickup, edge slide, Ctrl split, held Delete, X during drag, Undo and Save exercised. A drag just outside the midpoint translates the body. [Linux X11 and public reference review, 2026-12-22](../verification/retro-v05-fixed-pattern.md). Other paths retain earlier evidence only.

### W08-17

**Place and edit patterned copper** · Linux X11 on isolated Xvfb, 2026-12-16. [Altium signal-layer polygons](https://www.altium.com/documentation/altium-designer/pcb/signal-layer-polygons) and [Copperfold scope](polygon-pours.md#patterned-copper--2026-12-16).

- **Design result.** On a routed Power IO copy, placed a top GND 45° mesh in unused space with dead removal off. DRC returned no findings for mesh or outline. Gerbonara decoded one dark region with 143 clear openings, then one dark and one clear region for Outline Only. Both plots contained the perimeter. Only the mesh had metal at (10, 24.142) mm. Both were clear at (10, 24.7) mm. The plated file retained 19 holes. Undo, Save All and native reopen reproduced the original mesh PCB including 35 tracks. MCP switched through all four patterns and read each back. Engine tests exercise contact loss, cutouts, board mesh triangles, width rules and rejection of an over-dense grid.
- **Interaction.** Place → Polygon Pour, Hatched, Start Placement, four clicks and right-click produced visible diamonds. Right-click on perimeter → Polygon Actions → Properties → Outline Only → Apply cleared the interior. Tested toolbar Undo/Redo, cancellation with Escape after one corner and the empty-copper status with Use Board Outline. Tools menu, Active Bar, keyboard entry, numeric edits and other OSes unverified here. Copperfold uses a manager dialog and reports island count. No live Altium comparison.

- **V05 result.** Seven patterned witnesses compared across Gerber, terminals and mesh. Minimum length survives saturation. Unsafe plan markers refused.
- **V05 interaction.** Place → Polygon Pour, pause after two corners with Tab, change to 90°, resume and right-click. Polygon Actions → Properties → Outline Only → Apply removed the grid. Undo, Redo and Save exercised. [Linux X11 and public reference review, 2026-12-22](../verification/retro-v05-fixed-pattern.md). Other paths retain earlier evidence only.

### W08-18

**Place free pads and vias** · Linux X11, disposable routed Power IO, 2026-12-16. [Altium pads and vias](https://www.altium.com/documentation/altium-designer/pcb/pads-vias) and [local choices](pcb-primitives.md).

- **Design result.** Saved and reopened a GND via, surface pad and plated pad with unchanged PCB data. Gerbonara counted 21 plated holes, up from 19. DRC reported the isolated GND via. Engine tests connect two pours with a free via, check mask/paste, reject a collapsed annulus and confirm empty ECO. MCP placed and removed a pad.
- **Interaction.** Place → Via, click, right-click, P then P, repeated placement with Tab and Properties → Multi-Layer, Escape, pad drag and Save All exercised. Active Bar, context entry, Enter and other platforms unverified. Free vias require a net.

- **V06 result.** Through via retained copper and drill through No Net → GND → No Net, including tenting, native ID and Undo.
- **V06 interaction.** P V adopted VIN12 on its trace and remained unassigned on empty board. Active Bar pad, Tab, GND, Resume, Esc. [Linux X11 and reference review, 2026-12-22](../verification/retro-v06-primitives.md).

### W08-19

**Direct line and center arc** · Linux X11, routed Power IO copy, 2026-12-16. [Altium tracks and arcs](https://www.altium.com/documentation/altium-designer/pcb/tracks-arcs) and [scope](pcb-primitives.md).

- **Design result.** Saved an unassigned top line and a 270° arc crossing existing copper. DRC reported clearance conflicts. Gerbonara parsed 180 top copper objects. Tests check net contact, sweep reversal, bottom overlay separation and native round trip.
- **Interaction.** Used Place → Line, two clicks and right-click, then Place → Arc (Center), four clicks, Esc and Save All. The cursor preview completed the chosen sweep. Context, alternate keys, handles and other platforms unverified.

- **V06 result.** Independent film points distinguish quarter, reverse and full circle from overlay. Rounded chain undone in one step.
- **V06 interaction.** Place → Arc (Edge · 90°), Full Circle, center, sweep and radius handles. Place → Line, Shift+Space, 1, Escape, Undo and Redo. [Linux X11 and reference review, 2026-12-22](../verification/retro-v06-primitives.md).

### W08-20

**Selective keepouts** · Linux X11 on routed Power IO copy, 2026-12-16. [Altium keepouts](https://www.altium.com/documentation/altium-designer/pcb/object-specific-keepouts) and [scope](pcb-primitives.md).

- **Design result.** Placed an all-layer via-only fill around the added via. One board keepout finding, unchanged top Gerber. Engine tests check tracks remain allowed, top vs bottom enforcement, route warning, pour exclusion and native reopen.
- **Interaction.** Place → Keepout → Fill, Tab, toggled restrictions, Resume, two clicks, Escape and Save All. Magenta area remained visible. Alternate entries, other shapes and platforms unverified in the GUI.

- **V06 result.** Via-only restriction catches 0.10 and 0.19 mm gaps under 0.20 mm clearance and permits 0.21. The keepout alone changed no films.
- **V06 interaction.** Place → Keepout → Fill, Tab, Vias only, Resume, rotation handle and corner resize. Esc completed Solid Region. [Linux X11 and reference review, 2026-12-22](../verification/retro-v06-primitives.md).

### W08-21

**V07 · Linux X11 · 2026-12-22** · [Public references](retro-v07-profiles.md) · [Evidence and limits](../verification/retro-v07-profiles.md)

- Design check on routed Power IO copies. Independent outline read verified a closed perimeter and two internal contours with 19 plated hits. Duplicate contours reject.
- Interaction check. Design → Board Shape → Define Board Cutout, Shift+Space, Enter and Esc, then Edit Board Shape and Arc-mode drag after reopen. Planning → Place and context Polygon Actions → Modify Polygon Border also exercised.

**Physical board profiles** · Linux X11 on routed Power IO copy, 2026-12-16. [Altium board shape](https://www.altium.com/documentation/altium-designer/pcb/defining-board-shape) and [scope](pcb-primitives.md).

- **Design result.** Saved a rectangular opening, a 1 mm round-ended slot and a rounded upper-left board corner. Gerbonara parsed 85 segments with degree two at every endpoint. Tests verify an empty point in the slot in the 3D substrate mesh, rejection of overlapping openings, pour exclusion and save/reopen.
- **Interaction.** Design → Board Shape → Define Board Cutout, four clicks and right-click, Routed Slot with two clicks, Escape, Edit Board Shape and Shift+drag, right-click and Save All. The 2D preview showed both openings and the rounded profile. Corner gesture is Copperfold-specific. Alternate entries and other platforms unverified.

### W08-22

**V07 · Linux X11 · 2026-12-22** · [Public references](retro-v07-profiles.md) · [Evidence and limits](../verification/retro-v07-profiles.md)

- Design check on routed Power IO copies. PCB references followed moved owners. Independent plots verified mirrored marks, projected distances and process artwork on both faces.
- Interaction check. Place → String, Tab, L, Space, X and click. Place → Dimension → Linear, click and Enter, third point, overlap selection, owner drag, deletion choices and Undo. Process Fill and both shortcuts exercised. Other handle and keypad combinations unverified.

**Place process apertures and drawing details** · Linux X11 on routed Power IO copy, 2026-12-16. [Altium text](https://www.altium.com/documentation/altium-designer/pcb/text-objects), [drawing details](https://www.altium.com/documentation/altium-designer/pcb/including-design-details) and [scope](pcb-primitives.md).

- **Design result.** Saved and reopened the same PCB with all five manual object groups. Gerbonara parsed ten plots. A mask flash at (18, 2.5) mm and paste flash at (21.5, 2.5) mm appeared on the correct top plots. Mechanical 1 had 121 strokes. Tests check mirrored bottom text, aperture side isolation, undo/redo and no new copper. The intentionally conflicting arc on the accumulated fixture reports three object pairs after eliminating duplicate chord reports.
- **Interaction.** Place → String, Linear Dimension, Solder Mask Opening and Paste Mask Opening, repeated click placement, right-click and Esc. The dimension read 50.00 MM across the board and both apertures were visible in distinct colors. Selected output layers via MCP. Context menu, rotation keys and other platforms unverified here.

### W08-23

**Route to free objects** · Linux X11 on routed Power IO copy, 2026-12-16. [Interactive routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) and [scope](pcb-primitives.md).

- **Design result.** The desktop placed a free pad and assigned GND in Properties. MCP added a second pad. Routing added one top track, 35 to 36. Saved and reopened PCB data matched. Gerbonara measured the new path from (40, 4) to (34, 4) mm. The accumulated copy retained deliberate keepout, unconnected and clearance violations. This is a geometry check, not a production board. Separate MCP readback tested lock/unlock on all placed board primitive kinds and creation/removal of a via and keepout track, arc and region.
- **Interaction.** Used Active Bar Pad, Esc, click, Properties net dropdown and Apply. Active Bar Interactive Routing picked up the first free pad at its center and completed at the other on click. Save All and reopen preserved it. Desktop test pickup_matches_free_pad_and_fixed_stroke_geometry covers a free terminal and direct stroke. Other platforms, alternate routing entries and arc pickup by hand unverified.

- **V06 result.** GND track 36 retained both terminal contacts through drag and Undo. Independent film confirmed continuous copper between pad centers and unchanged 19 plated hits.
- **V06 interaction.** Picked up and completed via Active Bar. Drag retained connection. Edit → Move → Move left copper and triggered the antenna check. [Linux X11 and reference review, 2026-12-22](../verification/retro-v06-primitives.md).

### W08-24

**V08 · Linux X11 · 2026-12-22** · [Public sources](retro-v08-stack.md) · [Evidence and limits](../verification/retro-v08-stack.md)

- Design check on routed Power IO copies. A new inner plane retained its GND assignment and neighbor identities through reorder and reopen. Output subsets followed their selected foils.
- Interaction check. Layer tab context and Design menu, Presets, row context Insert Layer Below → Plane, history, Layer Down, Ctrl+S and saving both documents.

**Define and revise a stack** · Linux X11, 2026-12-16–17. [Layer Stack Manager](https://www.altium.com/documentation/altium-designer/pcb/defining-layer-stack), reviewed 2026-12-16.

- **Design result.** Used a disposable routed Power IO copy. Applying the four-layer preset preserved 35 tracks and clean DRC. Both inner plots appeared in the output job. Engine tests check stable slots across ordering, rejected duplicate identities, output job undo, removal guards and the 64-layer mask boundary.
- **Interaction.** Opened the PCB from Projects, chose Design → Layer Stack Manager → Presets → 4 Layers, inspected Impedance, added a via type, clicked Apply and Save All. The four tabs appeared in stack order. Rechecked name visibility and Up/Down captions. The manager is a window. Draft recovery, reorder mouse targets, context menus, alternate keys and custom material entry remain unverified.

### W08-25

**V08 · Linux X11 · 2026-12-22** · [Public sources](retro-v08-stack.md) · [Evidence and limits](../verification/retro-v08-stack.md)

- Design check on routed Power IO copies. Two new runs connected through one laser hit with distinct 1.00 and 0.65 mm lands and no other layer flashes. Open end reported.
- Interaction check. Ctrl+W at J1, Ctrl+L, Shift+V, keypad minus, 6 cycle, 8 list and Esc, Backspace, Enter, Undo/Redo.

**Route between foils** · Linux X11, 2026-12-16–17. [Routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) and [pads and vias](https://www.altium.com/documentation/altium-designer/pcb/pads-vias), reviewed 2026-12-16.

- **Design result.** Configured Top to Mid-Layer 1 as a microvia with a 650 µm inner land. The test deliberately used a large drill for visibility. Power IO went from 35 to 37 tracks. DRC reported the deliberately open VIN12 stub. Native PCB readback matched before and after restart. Gerbonara 1.6.3 decoded one 0.300 mm hit at (7, 5.5) mm in micro-L1-L2.drl and 19 separate through hits. Top had one 1.000 mm land and Mid-Layer 1 had one 0.650 mm land at the transition. Neither remaining foil had that flash. The engine tests also cover a buried leg, different-net overlap on reached and unreached foils and a round free pad. These dimensions are test inputs only.
- **Interaction.** Chose Mid-Layer 1, Route → Interactive Routing, clicked J1's VIN12 pad and placed bends. Right-click and Escape left no route. Repeated, selected Top at the waypoint, clicked the final point and pressed Enter. Saw a gold inner segment, via and red top segment. Escape returned to selection. Ctrl+W, keypad star, Ctrl+L, alternate mouse targets, manual pad overrides and context menus remain unverified on multilayer.

### W08-26

**V08 · Linux X11 · 2026-12-22** · [Public sources](retro-v08-stack.md) · [Evidence and limits](../verification/retro-v08-stack.md)

- Design check on routed Power IO copies. Positive copper joined GND and isolated VIN12 by 0.20 mm. Independent estimates matched 66.62 Ω and 42.28 Ω.
- Interaction check. Double-click active plane copper, Split Plane net choice, Cancel, OK, Undo, Shift+S, 3. Impedance tab width and length edits.

**Inspect internal planes and depth** · Linux X11, 2026-12-17. [Internal and split planes](https://www.altium.com/documentation/altium-designer/pcb/internal-power-split-planes) and [stack definition](https://www.altium.com/documentation/altium-designer/pcb/defining-layer-stack), reviewed 2026-12-16.

- **Design result.** Assigned GND to Mid-Layer 2 without a drawn polygon. Gerbonara decoded 43 objects on that foil, previously 19. No extra DRC findings. Renamed the layer through attached MCP, saved via desktop and compared identical PCB snapshots across restart. Engine tests cover separate plane and split nets, additional dielectric thickness changing scene depth, KiCad inner tracks and microvia import, and approximate impedance and delay. No hardware or manufacturing validation.
- **Interaction.** Used Signal / plane → Plane · GND and Apply. Selected the tab, observed clearance rings and thermal spokes and used 3 to inspect the board. The impedance tab displayed Ω, ps/mm and total ps. Polygon-based split placement differs from Altium's plane tools. Split mouse editing, custom width entry, alternate keys and context menus remain unverified. See [current limits](layer-stack.md#electrical-estimates-and-limits).

### W08-27

**V08 · Linux X11 · 2026-12-22** · [Public sources](retro-v08-stack.md) · [Evidence and limits](../verification/retro-v08-stack.md)

- Design check on routed Power IO copies. Placed spans and their member IDs agreed with the exported report. Revised nested pairs cleared advisory findings.
- Interaction check. Via Types and selected definition Properties, stack symmetry and optional Mirror. Stage and alternate entry evidence in V08.

**Review via lamination** · Linux X11, 2026-12-17. [Altium stack manager](https://www.altium.com/documentation/altium-designer/pcb/defining-layer-stack) and [Eurocircuits build examples](https://www.eurocircuits.com/tips-tricks/blind-and-buried-vias/) reviewed the same day. [Process assumptions](layer-stack.md#lamination-review).

- **Design result.** On a disposable routed Power IO copy, MCP defined six layers and unused L2–L4 and L3–L5 types. DRC stayed clean. After desktop correction and Save All, the reopened PCB matched exactly with 35 original tracks. Placing conflicting vias via attached MCP produced two odd-foil warnings and one overlap warning identifying both vias. Engine tests cover repair, alignment, nesting, laser exclusions and reordered endpoints.
- **Interaction.** Opened the PCB from Projects and used Design → Layer Stack Manager → Via Types. Observed the three yellow warnings, removed both definitions and used Add via from Layer 2 to define L2–L5 and L2–L3. The warnings cleared and the review displayed L2–L3 before L2–L5. Applied and saved. This advisory has no dedicated shortcut. Alternate entry, context menus, DRC cross-selection and non-Linux platforms remain unverified.

### W08-28

**Scope and prioritize PCB rules** · Linux X11 (Xvfb), 2026-12-17. [Constraint Manager](https://www.altium.com/documentation/altium-designer/sch-pcb/constraint-manager) and [rule scoping](https://www.altium.com/documentation/altium-designer/pcb/defining-scoping-managing-design-rules). See [physical rules](physical-rules.md).

- **Design result.** On a disposable routed Power IO copy, grouped VIN12 and +5V. The first rule supplied width 150/292/500, clearance 250, via diameter 500/650/900 and drill 200/300/400 µm. Added a width-only VIN12 + J1 + Top Layer rule and moved it above the class. Applicable Rules and attached MCP resolved 250 µm preferred width on top with clearance and both via sizes inherited from the class. Bottom retained the class width in MCP. Undo restored the complete reopened PCB except for the document revision. Engine tests cover invalid members, dangling scopes, stale edits, priority and native persistence.
- **Interaction.** Opened the PCB from Projects, Design → Constraint Manager → Net Classes, checked both nets and selected the class in Physical Rules. Enabled size fields and dragged preferred width. Second pass used the Net, Component and Layer selectors, Move Up, Apply PCB Rules and Applicable Rules. Undo with a third row pending disabled Apply and showed the reload warning. Reload discarded that draft. Alternate keys, context entry and parity with Altium spreadsheet editing are unverified. Arbitrary queries and object-pair matrices remain open.

**V09 · Linux X11 · 2026-12-22** · [References and scope](retro-v09-rules.md) · [Evidence](../verification/retro-v09-rules.md) · [Adjacent tasks DC-221–222](../plans/deferred-capabilities.md)

- Design check. Priority and inherited widths gave 250/292 µm on VIN12 Top/Bottom. Undo, Redo, disable, membership, source conflicts, stale replacement and repair of an older incompatible override exercised.
- Interaction check. PCB Constraint Manager → Physical, Ctrl-click two nets, context class creation, save, concurrent edit, refresh cancel and discard. Rules dialog → document → dialog, Apply then Cancel retained 260.

### W08-29

**Route and diagnose scoped copper** · Linux X11 (Xvfb), 2026-12-17. [Interactive routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) and [rule evaluation](https://www.altium.com/documentation/altium-designer/pcb/defining-scoping-managing-design-rules).

- **Design result.** The VIN12 route on the disposable board added track 36 at 114961 native units (0.292 mm rounded). Save All, process restart and document_get reproduced the complete PCB exactly. DRC identified U2 pad 1 against a +5V track at 0.236398 mm versus 0.25 mm with the class rule name. The intentionally unfinished route also produced the expected antenna finding. Tests in hug_routing compare LED_A shove with increased spacing and atomic rollback at 5 mm. routing_styles exercises a rejected width and both layer transitions with the bottom rule determining via sizes.
- **Interaction.** Used Route menu interactive routing from the lower J1 pad, observed Rule Preferred 0.292 mm and via 0.65/0.3 mm. Clicked waypoints, Enter, Escape and Save All. Tools → Design Rule Check → Run Design Rule Check, selected the clearance finding in Messages and clicked Edit Rule. The correct row opened. Alternate entry, scoped push and multilayer transitions via desktop gestures remain unverified.

**V09 · Linux X11 · 2026-12-22** · [References and scope](retro-v09-rules.md) · [Evidence](../verification/retro-v09-rules.md) · [Adjacent tasks DC-221–222](../plans/deferred-capabilities.md)

- Design check. Class-only route added track 36 at 114961 native. With Connector it used 98425. Binary inspection identified Power Class at 0.236398 vs 0.25 mm in both orders. Rerun after spacing change removed the gap finding.
- Interaction check. Ctrl+W, J1, 3/4, Shift+W/V, Tab, Shift+R, click and Enter. Right-click Applicable Unary and Binary Rules including overlaps and cancellation. Edit Rule reached Power Class in all modes.

### W08-30

**Apply fabrication floors and construction limits** · Linux X11 (Xvfb), 2026-12-17. [Altium stack management](https://www.altium.com/documentation/altium-designer/pcb/defining-layer-stack) and [Eurocircuits mechanical builds](https://www.eurocircuits.com/tips-tricks/blind-and-buried-vias/). The named profile editor is a Copperfold design.

- **Design result.** Enabled a review profile on the W08-28 copy. The drill minimum increased from 200 to 300 µm in Applicable Rules, while the saved class retained 200 µm. Profile and activation persisted. Engine tests exercise L1–L2 on a four-layer stack with review, through only, standard and reversed builds. A through-only profile rejects a routed blind/buried proposal without leaving holes. The default unprofiled case still emits span-specific drill programs.
- **Interaction.** Used Design → Constraint Manager → Fabrication → Add Profile, selected its radio button, applied and inspected VIN12. Reopened and checked active profile. Construction menu alternatives, Edit Profile from Messages, context entry and shortcut behavior are unverified on desktop. No manufacturing approval is implied.

**V09 · Linux X11 · 2026-12-22** · [References and scope](retro-v09-rules.md) · [Evidence](../verification/retro-v09-rules.md) · [Adjacent tasks DC-221–222](../plans/deferred-capabilities.md)

- Design check. Active profile raised class drill floor from 200 to 300 µm. Restoring the base rule retained 200. Impossible combinations refused. Free drill and inner land controls caught.
- Interaction check. Messages → Edit Profile opened Gap floor in Rules and managed projects. Cleared profile and confirmed restored limits. Legacy Edit Profile and physical blind transition gestures remain unverified.

### W08-31

**Bring KiCad copper and constraints into a native project** · Linux X11 (Xvfb), 2026-12-17. [Altium Import Wizard](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import) and [KiCad PCB Editor](https://docs.kicad.org/9.0/en/pcbnew/pcbnew.html). See [translation limits](kicad-project-import.md).

- **Design result.** Imported a disposable copy of fixtures/kicad_rules/Dual.kicad_pro. The four-layer board matched VCC across both sheets, passed DRC and returned identical PCB data after reopening. Source files stayed unchanged. Independent Gerber and drill parsing checked the 0.2 mm curved connection, 1 mm hatch pitch on two layers, selective keepout and 0.3 mm L1–L2 drill. KiCad CLI 10.0.6 confirmed VCC and the class order, zero opens and two missing library warnings for embedded test footprints. Removing the arc in an engine test breaks connectivity.
- **Interaction.** File → Import Wizard, typed the project path, Next, inspected the named unsupported pair rule warning, Back, Next, Finish. Double-clicked PCB1.edapcb to inspect the arc, via and hatching. Design → Constraint Manager → Applicable Rules showed VCC top width 0.15/0.4/0.65 mm from Route envelope, Local and Route envelope respectively, and 0.305 mm clearance. Browse, keyboard and context alternatives, other platforms and live Altium comparison remain unverified.
- **Open gaps.** Disposable KiCad demo imports stopped at P102 pad teardrops (complex_hierarchy), missing U1 footprint (both ecc83-pp versions), buses (interf_u) and off-board or multi-unit IC1 (multichannel_mixer). No complete import claimed for those designs.

**V09 · Linux X11 · 2026-12-22** · [References and scope](retro-v09-rules.md) · [Evidence](../verification/retro-v09-rules.md) · [Adjacent tasks DC-221–222](../plans/deferred-capabilities.md)

- Design check. Reopened Dual after moving the source. Matched VCC, measured pitch on both hatch layers, confirmed keepout on Top, clean DRC and an open after removing the arc. Compared separate laser and mechanical lands, bores and Excellon hits.
- Interaction check. File → Import Wizard, Browse with KDE tags warning, Back, Cancel, typed path, Next and Finish. Unsupported pair stayed in the report. No new claim for unrelated demo imports.

### W08-32

**Size a route and revise connected copper** · Linux X11 (Xvfb), 2026-12-17. [Interactive routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive), [shortcuts](https://www.altium.com/documentation/altium-designer/shortcut-keys/pcb-editors). [Limits](pcb-routing.md#local-routing-assistance--2026-12-17).

- **Design result.** On disposable catalog_power_io the J1–J2 slide bent around fixed pads, displaced LED_A and passed attached MCP DRC. Undo restored all PCB fields except revision. Two D1 drags refitted the tracks with clean DRC. Save All and reopen reproduced identical PCB data. hug_routing verifies wide/narrow/wide draft and commit, undo, a four-via cascade and locked-tail rejection. connected_component_drag covers repeated moves, offset entries and via retention.
- **Interaction.** Dragged the rail down in default Push, released, Ctrl+Z, Ctrl+W, opened Properties, enabled Auto neck-down and saved 0.25 / 0.6 / 0.3 mm in Routing favorites. Escape, dragged D1 by its body twice and clicked Save All. Favorite recall after restart, narrow channel and via row gestures, blocked release and alternate entries remain unverified on desktop. KiCad stores resulting tracks and vias, with no desktop gesture state imported.

**V10 · Linux X11 · 2026-12-22** · [References and scope](retro-v10-revise.md) · [Evidence](../verification/retro-v10-revise.md) · [DC-223–226](../plans/deferred-capabilities.md)

- **Design result.** Reopened 0.80 → 0.62 → 0.80 mm through two vias with 0.20 mm clearance. Repeated D1 pickup refitted both arms cleanly. Blocked slide stopped at the last clear preview.
- **Interaction.** Route → Interactive Routing and Ctrl+W, Properties → Auto Shrinking, Shift+W/V, favorite across restart, Shift+R during body drag, release and undo. Rule changes during favorite recall and beta slide centering unverified in X11.

### W08-33

**Edit and unwind selected copper** · Linux X11 (Xvfb), 2026-12-17. [Altium interactive routing, gloss and unwind](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive).

- **Design result.** On a disposable catalog_power_io copy, removing one LED_A edge opened R1 pad 2. Undo cleared DRC. Unwinding a run and then its arc exposed the next straight edge. Two undos restored all PCB fields except revision. Engine tests in route_edit check selected simplification, retracing only the middle segment, preserving both surviving pieces, blocked operations and exact arc progression even when end caps overlap.
- **Interaction.** Right-click → Un-Route Segment, Ctrl+Z, click segment → Ctrl+Delete and Backspace. Saw adjoining copper selected and airwires return. The Route menu displayed Gloss Selected and Retrace Selected. Their desktop execution, contextual retrace, continuation through vias and alternate keyboard entries remain unverified. Free pad unwinding and implicit endpoint selection remain open.

**Round routing and add terminal copper** · Linux X11 (Xvfb), 2026-12-17. [Interactive routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) and [teardrops](https://www.altium.com/documentation/altium-designer/pcb/removing-unused-pads-adding-teardrops).

- **Design result.** Saved a 0.5 mm fillet on LED_A and one generated teardrop. Reopened the PCB unchanged with clean DRC. In a separate catalog copy, replacing the +5V rail produced three straight runs and two routed arcs. Engine tests reject overlapping trims, locked edits and lost branches. Un-Route Net preserves independent artwork. MCP smoke unwinds, replaces, rounds four corners and adds a teardrop with clean DRC. The KiCad wizard imported the Dual fixture with one saved teardrop, the original arc, matched VCC and identical reopened PCB. Independent CAM parsing sampled the taper beyond the pad and trace. KiCad CLI reported no opens, two library warnings and a legacy zone-fill notice. The complex_hierarchy demo advanced past P102 teardrops to a U101 offset drill.
- **Interaction.** Route → Round Selected Corners → Apply and Tools → Teardrops → Add → Apply. Deleted the J1–J2 track, Ctrl+W, clicked J1, Shift+Space for 45° with arc, clicked waypoint, Space to reverse the next bend, clicked J2, Escape and Save All. Saw the rounded draft, then reopened with matching geometry. File → Import Wizard → Next → Finish and double-click PCB1 showed the imported taper at D1. Radius entry, 90° with arc, context rounding, Remove via dialog, Windows and macOS remain unverified. [Routing limits](pcb-routing.md#selected-routing-and-curved-tracks--2026-12-17) include fixed teardrops, sampled CAM arcs and incomplete traversal across arcs. No licensed Altium comparison.

**V10 · Linux X11 · 2026-12-22** · [References and scope](retro-v10-revise.md) · [Evidence](../verification/retro-v10-revise.md) · [DC-223–226](../plans/deferred-capabilities.md)

- **Design result.** Middle-edge removal kept two stubs through restart. The selected corner produced one tangent arc. Two selected terminal sites produced two owned regions. Independent plot measurements and legacy retention checks passed.
- **Interaction.** Right-click Un-Route Segment and Round Following Corner, Ctrl+Delete, Backspace refusal, Ctrl+Alt+G, Shift+Space, Space, radius steps and Tools → Teardrops with location report. Wizard import, complete arc and via keyboard traversal and .REP comparison unverified here.

### W08-34

**Plan placement and copy a channel** · Linux X11 (Xvfb), 2026-12-17. [Rooms](https://www.altium.com/documentation/altium-designer/pcb/rooms), [layout replication](https://www.altium.com/documentation/altium-designer/pcb/layout-replication) and [placement rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/placement). [Scope and reproducible cases](pcb-placement.md).

- **Design result.** On a catalog Power IO copy saved a four-corner room around J1. Confirmed membership and geometry via MCP with clean DRC. Reopened the Dual coupon with the second 3 mm VCC track translated 10 mm. Independent Gerber readback confirmed both paths. Two stub findings and one unfinished VCC connection are expected on this stripped example. Engine tests also displace the target component, remap a local net and via, move a routed room, reject locked edits, check height and spacing, undo and reopen. A KiCad project copy with a locked footprint preserved its lock.
- **Interaction.** Used Design → Rooms → Define Rooms, clicked J1, Create from selection, Apply and Save All. On Dual used Design → Rooms → Copy Room Formats with A and B and routing enabled. Repeating the copy blocked Apply. Escape closed the draft. Numerical vertex, rotation, reflection, alignment with locked members, context access and alternative shortcuts remain unverified on desktop. Direct polygon drawing and spatial routing rules remain open.

**V11 · Linux X11 · 2026-12-22** · [Public references](retro-v11-rooms.md) · [Evidence](../verification/retro-v11-rooms.md) · [DC-227–231](../plans/deferred-capabilities.md)

- **Design result.** J1 retained a four-corner room and clean DRC. Dual translated the member and attached track. Copy added one track at +10 mm, retained two intended stubs and one open. Checked the independent plot. KiCad retained both placement-only members.
- **Interaction.** Overlap picker → Component, Design → Rooms → Create Rectangular Room from selected components. Moved interior, Ctrl-clicked edge, deleted vertex, slid edge, double-clicked boundary, cancelled and undid. Copy Room Formats accepted both targets and cancelled on right-click after Enter. Guides, context carry and full ECO pruning not independently exercised on desktop.

### W08-35

**Create packages and manage inner copper** · Linux X11 (Xvfb), 2026-12-17. [Footprint Wizard](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint), [pad stacks](https://www.altium.com/documentation/altium-designer/pcb/pads-vias) and [unused pads](https://www.altium.com/documentation/altium-designer/pcb/removing-unused-pads-adding-teardrops).

- **Design result.** Saved a 33-pad QFN on disposable Power IO. Verified generated examples for eight families and rejected overlapping lands. Independent CAM on the QFN coupon identified 32 perimeter apertures and four 1.2 mm square paste windows. On PGA, A1 persisted at 1900 µm on inner 1. The separate CAM case verified 36 plated drills, one enlarged land and 35 flashes on inner 2 after unused land omission. MCP generated a preset and saved a BGA. The atlas includes eight example cards.
- **Interaction.** Tools → Footprint Wizard, inspected BGA, chose QFN, inspected four windows, opened Component Editor → PCB Footprint and clicked Save to Project. Design → Pad Stacks, selected U1, enabled A1 Mid-Layer 1, entered 1.9, pressed Enter, applied and saved. Library context entry, desktop slot editing, unused-land removal gesture and alternate entry points unverified. The editor uses project components. Full custom per-layer shapes and IPC calculation remain open.

**V11 · Linux X11 · 2026-12-22** · [Public references](retro-v11-rooms.md) · [Evidence](../verification/retro-v11-rooms.md) · [DC-227–231](../plans/deferred-capabilities.md)

- **Design result.** A1 inner 1 measured 1.90 mm, inner 2 omitted one land and retained 36 drills. Verified connected and uncertain retention. All eight package previews matched created pad geometry and reopened library.
- **Interaction.** Tools → Remove Unused Pad Shapes, U1, A1, set both overrides, checked omission count, applied and saved. See V11 evidence for wizard and slot checks. Automatic IPC generation remains open.

### W08-36

**Escape and protect package connections** · Linux X11 (Xvfb), 2026-12-17. [Fanout](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive), [routing rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/routing) and [shielding](https://www.altium.com/documentation/altium-designer/pcb/via-stitching-via-shielding).

- **Design result.** On a four-layer 6 × 6 BGA coupon, saved and reopened twelve tracks and six vias with zero DRC findings. Gerbonara matched the six diagonal top tracks, six inner tracks, via centers and receiver drills. On the QFN coupon a 2 × 2 thermal array at 1.5 mm pitch reopened cleanly. The independent 1.2 mm pitch case yielded four plated holes. Engine tests reject duplicate routes, oversized arrays and a shield too close to its source. A two-sided shield added two tracks and twelve vias. Zero pitch generated traces alone.
- **Interaction.** Route → Fanout, selected U1, clicked C1 through C6, accepted positive 0.635 mm offsets, typed 5 mm, pressed Enter, picked Mid-Layer 1, checked preview counts, applied and saved. Route → Thermal Via Array, clicked U1 and pad 33, reviewed four markers, applied and saved. Shield gestures, context menus, hotkeys and the final preview spacing and shape refinements remain unverified. Explicit offsets replace automatic direction selection. No complete-package automatic escape claim. Windows, macOS and live Altium comparisons unverified across W08-34 through W08-36.

**V11 · Linux X11 · 2026-12-22** · [Public references](retro-v11-rooms.md) · [Evidence](../verification/retro-v11-rooms.md) · [DC-227–231](../plans/deferred-capabilities.md)

- **Design result.** Verified six diagonal entries, six inner exits, six via drills and six receivers on BGA. QFN retained four plated vias. Both projects reopened clean. Guard edges and drill pitch checked separately on an isolated coupon.
- **Interaction.** Route → Fanout → Selected Components with empty selection refused. Component → U1 → C1 through C6, Enter, Mid-Layer 1. Missing exact span refused with guidance. Through fallback confirmed explicitly. Thermal Via Array → U1 → 33 → 1.2 mm → Apply. Pad-only entry, component context and live shield selection unverified here.

### W08-37

**Transfer differential intent and inspect coupling** · Linux X11 (Xvfb), 2026-12-17. [Differential pairs](https://www.altium.com/documentation/altium-designer/pcb/high-speed-design/interactively-routing-differential-pairs) and [routing rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/routing).

- **Design result.** Renamed USB0 to USB0a in a disposable [signals_reference](pcb-signals.md#automation-and-verification) project, transferred one ECO row, saved and reopened with both PCB net identities. Engine tests cover net rename, removal, invalid anchors, suffix discovery, repeated channel isolation and rule priority. A copy of the KiCad Dual fixture imported a Supplies preference of 265 µm width and 338 µm gap and reopened unchanged. KiCad wizard interaction for this new setting remains unverified. Class settings alone create no pairs.
- **Interaction.** Place → Directives → Differential Pair opened the two-net selector. Edited its name and applied. Design → Update PCB Document showed Update differential pairs. Validated, executed and closed. Design → Differential Pairs Editor showed both assignments, 43.065 mm per lane, 38.991 mm coupled, 4.074 mm uncoupled and 0.350 mm gap on the routed coupon. The combined picker replaces individual on-wire directive placement. Nets panel, suffix dialog creation, shortcuts and other context entries remain unverified.

**V12 · Linux X11 · 2026-12-22** · [Public references](retro-v12-signals.md) · [Evidence](../verification/retro-v12-signals.md) · [DC-232–235](../plans/deferred-capabilities.md)

- **Design result.** USB0a reached PCB in one ECO update. Class USB persisted.
- **Interaction.** Selected a wire, Place → Directives → Differential Pair, edited and applied, Design → Update PCB Document, Validate then Execute. Local two-net picker.

### W08-38

**Route and edit a pair** · Linux X11 (Xvfb), 2026-12-17. [Interactive differential routing](https://www.altium.com/documentation/altium-designer/pcb/high-speed-design/interactively-routing-differential-pairs).

- **Design result.** USB saved two tracks, no vias, zero geometric skew and clean DRC. Re-routing across the original center changed both paths. Undo restored the earlier geometry and DRC stayed clean. On quad, the first pair left the other pair open as expected. Both pairs together produced eight tracks, four vias and clean DRC. MCP replaced a reopened USB route with an inner-layer exit and 2 mm via bank offset. Measured one via per member, zero mismatch, clean DRC. Independent Gerbonara checks on regenerated coupons verified plated drill coordinates, entry and exit copper and lane pitch.
- **Interaction.** Route → Interactive Differential Pair Routing → Route on PCB, clicked the lower J1 pad on one run and upper on another. Moved the mouse across the board, saw the pair preview with gap and skew, clicked and saved. Right-clicked one trace → Re-route Pair, inspected replacement warning, moved both paths, clicked, saved and used toolbar Undo. For quad chose each pair, Via to Inner(1) and Commit at Offset. Width cycling and right-click cancellation are unverified. Interactive movement rebuilds a bank. Arbitrary waypoint routing, repeated transitions, partial pickup and direct paired segment drag remain open. Engine tests cover locks, failed replacement, obstacle walks, moving the via bank and skew failure.

**V12 · Linux X11 · 2026-12-22** · [Public references](retro-v12-signals.md) · [Evidence](../verification/retro-v12-signals.md) · [DC-232–235](../plans/deferred-capabilities.md)

- **Design result.** USB two traces, clean. Replacement to Inner 1 verified against copper and holes.
- **Interaction.** Picked both polarities at opposite ends in separate runs, canceled the J2 preview, committed J1. Tab, mode, width, gap, transition and fixed style feedback. Whole banks only.

### W08-39

**Multi-route and exchange assignments** · Linux X11 (Xvfb), 2026-12-17. [Multi-routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) and [swapping](https://www.altium.com/documentation/altium-designer/sch-pcb/swapping-pins-pairs-parts).

- **Design result.** Eight-lane bus initially blocked on default spacing. After correcting the default, cancelled at revision zero, then committed all eight tracks at revision one with no DRC findings. Engine tests reject crossed banks and push an unlocked adjacent trace by shortening its entries. Separate quad copy reopened with J1 A1/B1 on USB1 P/N and C1/D1 on USB0 P/N. J2 stayed unchanged. Engine pin and pair swaps leave an empty forward ECO.
- **Interaction.** Route → Interactive Multi-Routing → All → Route on PCB. Moved to −1500 µm, Tab showed the offset, resumed, Esc cancelled. Repeated and clicked to commit. Tools → Configure Pin Swapping, checked differential exchange, selected the four J1 pads, reviewed and applied, then Save All. Selection prefill, hotkeys, alternate menus, manual lane reversal and single-pin desktop exchange remain unverified. Swap review updates both documents directly. Persistent swap groups and automatic suggestions remain open.

**V12 · Linux X11 · 2026-12-22** · [Public references](retro-v12-signals.md) · [Evidence](../verification/retro-v12-signals.md) · [DC-232–235](../plans/deferred-capabilities.md)

- **Design result.** Eight lanes in one undoable edit. Reviewed J1 pair exchange reopened with J2 intact and empty ECO.
- **Interaction.** Route → Interactive Multi-Routing, All, B, Shift+B, C and Tab. Ctrl+drag pads, held Active Bar, reversed lane blocked. Tools → Pin/Part Swapping, picked source and destination and confirmed both polarities.

### W08-40

**Inspect and constrain xSignals** · Linux X11 (Xvfb), 2026-12-17. [High-speed design](https://www.altium.com/documentation/altium-designer/pcb/high-speed-design) and [rule types](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/high-speed).

- **Design result.** On a disposable [USB coupon](pcb-timing.md), saved two paths and measured 41.823 mm on each. Reopening preserved both pad mappings. Engine tests cover series legs, branch exclusion, loop rejection, 0.522 mm of via travel, package length, unknown rates, width, plane coverage, missing returns, parallelism and group mismatch. A KiCad Dual copy transferred exact VCC bounds of 10–30 mm and two vias. Compound scope stayed unapplied.
- **Interaction.** Opened Design → xSignals, used From two-pad nets, inspected both rows and missing-delay indicators, applied and saved. The PCB Nets shortcut, individual series choices, profile editor, highlight, import wizard interaction, alternate keys and context entries are unverified. Supplied propagation and geometry data remain engineering inputs. No impedance solver or automatic series wizard.

**V12 · Linux X11 · 2026-12-22** · [Public references](retro-v12-signals.md) · [Evidence](../verification/retro-v12-signals.md) · [DC-232–235](../plans/deferred-capabilities.md)

- **Design result.** USB Path 1 at 43.065 mm persisted. Missing rates blocked delay checks with an active budget.
- **Interaction.** Ctrl+drag both pads, right-click → Create xSignal from Selected Pins, Reverse twice and Apply. No missing-span extrapolation.

### W08-41

**Tune a pair and one lane** · Linux X11 (Xvfb), 2026-12-17. [Length tuning](https://www.altium.com/documentation/altium-designer/pcb/high-speed-design/length-tuning).

- **Design result.** Pair preview and committed paths reached 43.823 mm each, with no DRC findings. Single-lane edit after reopen measured 45.823 / 43.823 mm. Undo restored 43.823 / 43.823 mm. Separate stdio MCP edits with a supplied 6000 fs/mm rate measured +12 ps per member. Gerbonara read 3.9996 mm total added length for a 4 mm target. Engine tests cover locked mates, native round-trip and undo.
- **Interaction.** Used Route → Interactive Diff Pair Length Tuning, clicked a straight track, moved along the run, used Tab to inspect both lanes, resumed and cancelled with Esc. Verified unchanged revision, restarted, clicked to commit and saved. Right-clicked the upper track → Interactive Length Tuning → Preview on PCB, clicked to commit and used toolbar Undo. The single Route entry, pair context entry, right-click cancellation and keyboard undo remain unverified. Fixed-lobe positioning differs from progressive placement. See [scope and remaining work](pcb-timing.md#interpretation-and-limits).

**V12 · Linux X11 · 2026-12-22** · [Public references](retro-v12-signals.md) · [Evidence](../verification/retro-v12-signals.md) · [DC-232–235](../plans/deferred-capabilities.md)

- **Design result.** Added 2 mm, measured 45.065 mm. Undo restored 43.065 and Redo survived reopening.
- **Interaction.** Track context → Interactive Diff Pair Length Tuning, gauge toggle, spacing, amplitude, fixed-style hints, right-click, Escape, repeat and commit. Ordinary track segments after placement.

### W08-42

**Split a plane and edit polygons** · Linux X11 (Xvfb), 2026-12-17. [Altium planes](https://www.altium.com/documentation/altium-designer/pcb/internal-power-split-planes), [polygon editing](https://www.altium.com/documentation/altium-designer/pcb/editing-polygonal-shaped-design-objects) and [plane rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/plane).

- **Design result.** The disposable four-layer copper_reference fixture has GND and split +3V3/+5V inner layers. MCP confirmed the additional desktop split, 45° angle, two conductors, then five outline vertices and clean DRC. Engine tests cover subtraction into independent pieces or a local void, combine, priority swap, shelving, restoration and KiCad drilled-only relief. Gerbonara sampled the intended power gap, continuous return and J1 diagonal two-spoke thermal on the baseline fixture after stitching and shielding.
- **Interaction.** Used Place → Split Plane, Fixed and two conductors, Start Placement, four clicks and right-click. Selected the inner layer, right-clicked inside → Polygon Actions → Properties → Edit Vertices, clicked an edge, dragged the inserted corner and finished by right-click. Observed Combine and Subtract entries. Applying those entries, Delete, alternate keys, component override UI and rank buttons remain unverified. Closed boundaries replace free dividing lines. See [implemented scope](polygon-pours.md#plane-and-polygon-workflows).

**V13 · Linux X11 · 2026-12-22** · [Public references](retro-v13-planes.md) · [Evidence](../verification/retro-v13-planes.md) · [DC-236–238](../plans/deferred-capabilities.md)

- **Design result.** The inserted split reopened with five corners and two conductors at 45°. The 0.5 mm split gap and local thermal controls were measured on independent films.
- **Interaction.** Place → Split Plane, Fixed, four clicks and right-click, Ctrl+drag inserted a vertex. PCB → Split Plane Editor, current-layer rebuild, parent properties, assignment and Undo. Uses closed positive boundaries.

### W08-43

**Stitch and shield** · Linux X11 (Xvfb), 2026-12-17. [Altium via stitching and shielding](https://www.altium.com/documentation/altium-designer/pcb/via-stitching-via-shielding).

- **Design result.** Added 39 staggered GND vias and 30 paired shield vias. The stdio test compared preview coordinates with committed vias. Gerbonara read 69 plated 0.30 mm holes and ten 0.50 mm component holes, checked both rows and sampled plane contact and clearance at each via. Engine tests cover undo, concave area confinement and rejection of an excessive grid or the mate as shield net.
- **Interaction.** Opened Tools → Via Stitching / Shielding → Add Stitching to Net and Add Shielding to Net. Checked the green preview, applied the staggered 6000 µm grid and enabled Differential pair with 3500 µm pitch and 1200 µm offset. On reopen, used Constrain Area, clicked six corners and right-clicked. Seven new sites appeared. Esc preserved the exact board and revision. Alternate entries, Back, Clear and keyboard completion remain unverified. Generated vias are independent. Shielding follows straight segments and can leave gaps.

**V13 · Linux X11 · 2026-12-22** · [Public references](retro-v13-planes.md) · [Evidence](../verification/retro-v13-planes.md) · [DC-236–238](../plans/deferred-capabilities.md)

- **Design result.** Legacy center commands gave 39 stitches and 30 shield vias. New edge Grid produced 26 shield vias on the same pair. Verified plated holes and both return layers.
- **Interaction.** Tools → Via Stitching / Shielding → Add Stitching to Net, reviewed count and applied two stitches on an isolated top return. Undo, Redo, Save All and reopen. Individual vias remain editable.

### W08-44

**Inspect and repair islands** · Linux X11 (Xvfb), 2026-12-17. [Altium polygon management](https://www.altium.com/documentation/altium-designer/pcb/signal-layer-polygons).

- **Design result.** A 0.089 mm² idle +5V island remained after via placement. Removing it left four pad-connected islands, 69 vias, three authored outlines and zero DRC findings. PCB snapshots before close and after reopen matched. Engine tests reconnected a separate isolated island by stitching, rejected removal of connected copper, checked a reference crossing adjacent same-net pours versus a split and rejected a nearby via isolated by a cutout.
- **Interaction.** Used Tools → Polygon Pours → Islands and Pour Order, chose the inner_2 plane, selected the zero-contact row, checked removal, applied and used Save All. Repeated save after allowing the preview transaction to finish and verified the cutout on disk. Context-menu review, reconnecting through the desktop and keyboard undo remain unverified. The preview is Copperfold-specific. Connectivity evidence does not measure return impedance.

**V13 · Linux X11 · 2026-12-22** · [Public references](retro-v13-planes.md) · [Evidence](../verification/retro-v13-planes.md) · [DC-236–238](../plans/deferred-capabilities.md)

- **Design result.** One 0.089 mm² island removed. Four pad-connected islands and 69 vias survived with no DRC findings. Reopened films and drill matched the stdio control.
- **Interaction.** Tools → Polygon Pours → Islands and Pour Order, Plane inner_2, zero-contact +5V row, checked removal, reviewed preview and applied. Saved and reopened. Local diagnostic only.

### W08-45

**Review open PCB connections** · Linux X11 (Xvfb), 2026-12-17. [Situs setup](https://www.altium.com/documentation/altium-designer/pcb/routing/situs-topological-autorouter) and [connectivity](https://www.altium.com/documentation/altium-designer/pcb/understanding-connectivity).

- **Design result.** On a disposable four-layer planning_reference project the desktop showed four eligible open connections. The D2 trial from J1-C1 to J2-C1 showed two groups becoming one with 40 mm of 0.25 mm track, no bends and no via. The attached session still had revision zero and no track. Engine tests checked explicit pad order, star source and connection filtering. A converted Dual KiCad board retained policy review notes and protected imported tracks and vias after native reopen.
- **Interaction.** Used Route → Auto Route → Setup… and clicked Try on Top Layer. Observed the connection list and trial summary. Straight trials are a Copperfold extension. Filters, imported note expansion, Stop, alternate menus and keyboard dismissal remain unverified in the desktop. No path finder or strategy passes.

**V14 · Linux X11 · 2026-12-22** · [Public references](retro-v14-guided.md) · [Evidence](../verification/retro-v14-guided.md) · [DC-240–242](../plans/deferred-capabilities.md)

- **Design result.** Four single edges at revision zero. Filtering to J1-C1 → J2-C1 retained all four board findings. Straight trial measured 40 mm without edits.
- **Interaction.** Setup → Rules, drill pairs and protected copper → Only → Try Top. Inspected score and endpoints. Busy Stop timing unverified visually.

### W08-46

**Apply and protect reviewed copper** · Linux X11 (Xvfb), 2026-12-17. [ActiveRoute](https://www.altium.com/documentation/altium-designer/pcb/routing/activeroute) and [pre-route protection](https://www.altium.com/documentation/altium-designer/pcb/routing/situs-topological-autorouter).

- **Design result.** Applying D2 reduced four opens to three. Save and reopen retained the track identity and generation record. The separate stdio fixture compared a forbidden and a legal proposal, rejected stale application and independently decoded a 40 mm top Gerber stroke. Engine tests exercised generated replacement, rejection of manual replacement and undo.
- **Interaction.** Clicked Apply reviewed route and Save All, then reopened Setup and saw Connected and one replaceable track. Verified disk state through a fresh session. Desktop retry after rejection, alternate entry, hotkeys and cancellation during a trial remain unverified. No coupled or guided path generation.

**V14 · Linux X11 · 2026-12-22** · [Public references](retro-v14-guided.md) · [Evidence](../verification/retro-v14-guided.md) · [DC-240–242](../plans/deferred-capabilities.md)

- **Design result.** D2 reduced two groups to one. Three opens remained. Stale, changed-width and superseded requests failed without editing.
- **Interaction.** Apply reviewed route then reopen Setup, checked connected and replaceable. Verified Undo recovery with the subsequent rule change.

### W08-47

**Set routing restrictions and recover** · Linux X11 (Xvfb), 2026-12-17. [Routing rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/routing), [clearance](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/electrical) and [SMT](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/smt).

- **Design result.** Restricting D2 to Bottom Layer produced DRC_ROUTING_PLAN on the existing top track. Undo removed the restriction finding and left three unrelated opens. Engine tests checked track-to-pad spacing, SMD exits, via overlap and narrow length across separate records.
- **Interaction.** From Setup used Routing rules… → Routing Topology, selected Bottom Layer only, Add From To and Starburst, clicked Apply PCB Rules and used toolbar Undo. Checked findings through the attached session. Direct Design menu, shortcuts, context menus and the Clearance & Escape and Routing Costs controls remain unverified in this run. See [9A limits](routing-planning.md).

**V14 · Linux X11 · 2026-12-22** · [Public references](retro-v14-guided.md) · [Evidence](../verification/retro-v14-guided.md) · [DC-240–242](../plans/deferred-capabilities.md)

- **Design result.** Bottom alone on a Top route gave DRC_ROUTING_PLAN. Saved Source persisted. Permitting Top cleared only that violation.
- **Interaction.** Setup and Design → Constraint Manager, last-layer warning, Source assignment and finding → Rule after restart. PCB panel → From-To Editor, pick two pads, Add, dashed line and Remove.

### W08-48

**Draw and adjust a route guide** · Linux X11 (Xvfb), 2026-12-17. [Altium ActiveRoute](https://www.altium.com/documentation/altium-designer/pcb/routing/activeroute).

- **Design result.** On a disposable four-layer planning_reference board, a 185 µm guide rejected the 250 µm D0 route. Widening to 385 µm showed a bent top trace with no new via. On a second copy, two middle lanes fit the default 1170 µm guide. Escape left zero tracks and four opens. Repeating and applying produced two four-vertex tracks and only the two unselected opens. The reopened PCB matched the saved snapshot.
- **Interaction.** Exercised Shift+A, direct airwire click, Alt-drag across two airwires right to left, Route Guide, point clicks, Backspace, Down, Up, right-click, Shift+A preview, failure text, Escape, Apply reviewed routes and Save All. Confirmed pads and existing copper stay visible. Left-to-right enclosure, Shift-add, Tab, context and active bar entries, and stopping a busy desktop worker remain unverified. The movable review panel and explicit apply are local choices.

**V14 · Linux X11 · 2026-12-22** · [Public references](retro-v14-guided.md) · [Evidence](../verification/retro-v14-guided.md) · [DC-240–242](../plans/deferred-capabilities.md)

- **Design result.** D0 blocked at 185 µm and previewed at 385. Two middle lanes at 1170 µm reopened with four vertices each. Editing during review discarded the preview.
- **Interaction.** Active Bar, bottom Panels, Shift+A, crossing drag, Ctrl+drag pads, click points, Backspace, arrows, right-click, Escape, repeat and Apply. View menu unverified.

### W08-49

**Distribute connections and keep pairs together** · Linux X11 (Xvfb), 2026-12-17. [Altium layers and pair routing](https://www.altium.com/documentation/altium-designer/pcb/routing/activeroute).

- **Design result.** With D0 already routed, three selected airwires produced one top and two bottom tracks. Undo restored three opens. Redo and reopen gave four tracks, identical PCB data and no DRC findings. Stdio review matched committed geometry and Gerbonara read back four 40 mm tracks on two layers on a separate copy. Engine tests exercised a locked escape, obstacle avoidance, off-grid precision, cancelled search, protected late lane, pair inclusion and two-lane rejection without edits. A disposable KiCad Dual source with a shortened track imported through convert_project, gained one bridge and reopened with original tracks, locked arc and blind via intact.
- **Interaction.** Used Route → ActiveRoute, dragged a crossing box, enabled Bottom alongside Top, inspected color and layer counts, applied, used Ctrl+Z, toolbar Redo and Save All. Pair selection through the desktop, KiCad wizard entry and alternative shortcuts remain unverified. [Supported geometry and limitations](guided-routing.md) include the parallel-bank restriction. No live Altium comparison.

**V14 · Linux X11 · 2026-12-22** · [Public references](retro-v14-guided.md) · [Evidence](../verification/retro-v14-guided.md) · [DC-240–242](../plans/deferred-capabilities.md)

- **Design result.** Applied three routes across two layers, reopened with no findings. USB pair both joined. Imported VCC bridged with original tracks, locked arc and blind via retained.
- **Interaction.** Route → ActiveRoute, one USB member and Shift+A. Cleared layer check for VCC fallback. Tested Undo, Redo and Save All on the bank. Pair guide boundaries checked in engine.

### W08-50

**Auto Route across obstacles** · Linux X11 (Xvfb), 2026-12-17. [Altium Situs](https://www.altium.com/documentation/altium-designer/pcb/routing/situs-topological-autorouter).

- **Design result.** On a fresh [six-lane fixture](../benchmarks/batch-routing.md), the preview completed six of six connections with 390.40 mm of copper, 64 bends and no vias. After application and Save All, attached MCP reported no DRC findings. A fresh session reopened identical PCB data and returned no findings.
- **Interaction.** Used Route → Auto Route → All…, deselected the two inner layers and Bottom, left the 500 µm grid, 25000 states and two passes unchanged, clicked Route All in Scope, inspected colored paths and counts, then used Apply reviewed routes. Other scope pickers, context entries and alternate shortcuts remain unverified. See [scope differences](batch-routing.md). No live Altium comparison.

**V15 · Linux X11 · 2026-12-22** · [Public references](retro-v15-batch.md) · [Evidence](../verification/retro-v15-batch.md) · [DC-243–244](../plans/deferred-capabilities.md)

- **Design result.** Six lanes in 390.40 mm, 64 bends and no vias. Fresh reopen identical to attached PCB, zero findings. Net classes selected four, named placement groups six.
- **Interaction.** Route → Auto Route → All, continue after preflight, Top only, Apply and Save All. Enter on pad, airwire and room. Component and Room Actions. Between Selected Components, Net Class and Component Class. Area cancellation.

### W08-51

**Stop and review partial routing** · Linux X11 (Xvfb), 2026-12-17. [Altium Situs](https://www.altium.com/documentation/altium-designer/pcb/routing/situs-topological-autorouter).

- **Design result.** On another six-lane copy, MCP still counted six opens after stopping. Applying the two completed routes left four opens. One Ctrl+Z restored six.
- **Interaction.** Used Route → Auto Route → All…, Pause at two of six, Resume and Stop. Inspected the retained preview and reasons for incomplete connections, clicked Apply partial result and used Undo. Stop may interrupt a search before a pass ends. Desktop Reset, Escape, Cancel and alternate entries remain unverified.

**V15 · Linux X11 · 2026-12-22** · [Public references](retro-v15-batch.md) · [Evidence](../verification/retro-v15-batch.md) · [DC-243–244](../plans/deferred-capabilities.md)

- **Design result.** Two completed routes remained speculative until Apply. D4 and D5 joined, four unrelated opens. Undo restored six.
- **Interaction.** Pause at 33%, checked menu Resume, used menu Stop and Apply partial results. Compared active session before and after. Stdio pause, resume, stop, cancellation and stale replay.

### W08-52

**Automatic layer transitions** · Linux, 2026-12-17. [Altium Situs](https://www.altium.com/documentation/altium-designer/pcb/routing/situs-topological-autorouter).

- **Design result.** The surface-pad barrier blocked routing with zero vias. With two vias allowed per connection, both connections completed with four through vias and no DRC findings. Gerbonara independently located four NC drill hits meeting tracks on both copper layers. Engine tests also exercised area filtering, priority, protection, insufficient via budget and exhausted retries.
- **Interaction.** Used MCP start, status and reviewed batch application in scripts/verify_planning.py. Replay with a stale revision was rejected. Desktop via budget controls and other platforms remain unverified.

**V15 · Linux X11 · 2026-12-22** · [Public references](retro-v15-batch.md) · [Evidence](../verification/retro-v15-batch.md) · [DC-243–244](../plans/deferred-capabilities.md)

- **Design result.** Barrier remained open with zero or one via allowed per path. Four drills met both films at budget two. KiCad VCC 1 mm bridge reopened clean with original tracks, arc and blind via.
- **Interaction.** Stdio preview, inspect, apply, undo, redo and reopen. Independent Gerber and drill readback. Native platform differences unverified.

### W08-53

**Globally Optimized Main** · Linux X11 (Xvfb), 2026-12-17. [Altium Situs routing strategies](https://www.altium.com/documentation/altium-designer/pcb/routing/situs-topological-autorouter).

- **Design result.** On a disposable six-lane board, Top alone connected six of six in one pass, previewing 345.84 mm, 60 bends, no vias and six optimized paths. DRC after Apply and Save All was clear. Ctrl+Z restored six opens, Ctrl+Y cleared them, and a fresh project owner reopened the saved board with no findings. See the [release comparison](../benchmarks/batch-routing.md#global-strategy-comparison).
- **Interaction.** Double-clicked PCB1.edapcb, used Route → Auto Route → All… → Strategy → Globally Optimized Main, disabled both inner layers and Bottom under Signal layers, left two passes and cleanup enabled, clicked Route All in Scope and reviewed counts before Apply reviewed routes. Other scopes, context entries, alternate shortcuts, escape during optimization, other platforms and a live Altium comparison remain unverified.

**V15 · Linux X11 · 2026-12-22** · [Public references](retro-v15-batch.md) · [Evidence](../verification/retro-v15-batch.md) · [DC-243–244](../plans/deferred-capabilities.md)

- **Design result.** Global completed six in 345.84 mm with 60 bends. Strict orthogonal and via preference together completed six in 438 mm using Top alone without diagonals.
- **Interaction.** Stdio control compared Default, Orthogonal, Via Miser, Global and combined options. See V15 for desktop observations.

### W08-54

**Selective rerouting and recovery** · Linux, 2026-12-17. [Altium conflict costs and cleanup passes](https://www.altium.com/documentation/altium-designer/pcb/routing/situs-topological-autorouter).

- **Design result.** Engine tests verified priority and a successful forced displacement, rollback of an impossible displacement, retention of an earlier generated route after a subsequent batch and Undo, stop before negotiation, 2–6 lane density samples and cleanup enabled versus disabled. Unit tests checked historical and layer-local costs, crowd-dependent spacing, blocked miters and removal of two unnecessary vias while retaining locked tracks.
- **Interaction.** scripts/verify_planning.py used MCP to preview and apply the two-connection surface-pad barrier with each strategy (Default and Globally Optimized Main). It checked global analysis counters, stale replay rejection, clean DRC and four plated drill hits coinciding with traces on both layers via Gerbonara. The desktop exposes combined cleanup and a review step. Separate Altium pass editing remains open. The forced displacement and stop cases were exercised through the engine only.

**V15 · Linux X11 · 2026-12-22** · [Public references](retro-v15-batch.md) · [Evidence](../verification/retro-v15-batch.md) · [DC-243–244](../plans/deferred-capabilities.md)

- **Design result.** Seven displaced owners were recovered alongside the eighth incoming connection. Attempt with nine restored the prior eight. Matched the reviewed conductors after replay.
- **Interaction.** Independent engine exercises and MCP job controls. Forced displacement and depth boundary exercised in tests only.

### W08-55

**Electrical groups in Auto Route** · Linux, 2026-12-17. [Altium differential routing](https://www.altium.com/documentation/altium-designer/pcb/high-speed-design/interactively-routing-differential-pairs), [matching](https://www.altium.com/documentation/altium-designer/pcb/high-speed-design/length-tuning) and [reference planes](https://www.altium.com/documentation/altium-designer/pcb/high-speed-design).

- **Design result.** The generated pair joined and undid both lanes together. A missing or out-of-scope mate could not commit. Both timed lanes reached 42 mm within tolerance, respected profile width and failed closed with the reference missing. A rating below load failed validation. A zero via rating blocked the barrier. A sufficient rating permitted two vias. See [electrical benchmark scope](../benchmarks/batch-routing.md#electrical-and-recovery-suite).
- **Interaction.** Tested these board results via the shared engine. The desktop All command and the Power ratings section were opened on an isolated X11 fixture. Entering ratings, paired and timed scope selection through the GUI, other entry points and other platforms remain unverified. The rating fields are Copperfold inputs. No licensed comparison.

**V15 · Linux X11 · 2026-12-22** · [Public references](retro-v15-batch.md) · [Evidence](../verification/retro-v15-batch.md) · [DC-243–244](../plans/deferred-capabilities.md)

- **Design result.** Timed lanes reached 42.001 mm each. Checked restricted pair, already-routed mate, power and drill limits, via count and clipped reference edge.
- **Interaction.** Engine fault and control fixtures. Electrical strategy checks do not establish automatic signal integrity analysis.

### W08-56

**Strategy editing and congestion analysis** · Linux X11 (Xvfb), 2026-12-17. [Altium Situs strategies](https://www.altium.com/documentation/altium-designer/pcb/routing/situs-topological-autorouter).

- **Design result.** On a fresh six-lane copy, Analyze showed 24 pressure cells without adding tracks. Routing connected six of six with 345.84 mm and 60 bends. Apply reviewed routes and Save All produced a clean DRC, confirmed on reopen. In a second process the saved strategy loaded with the retry intact. Updating it reordered the saved retries and retained the explicit width only on the selected pass. The preference file contained no selected nets, layers or power ratings. MCP analysis returned zero proposals. The custom retry test recovered a blocked channel after an earlier attempt without displacement.
- **Interaction.** Used Route → Auto Route → All… → Globally Optimized Main → Strategy Editor, typed a name, added a retry, saved, chose Top alone and clicked Analyze. Clicking an open row highlighted the direct line and endpoints over the heat map. Used Route All in Scope, inspected counts and applied. Exercised Load, Unspecified width, Via Miser, Up and Update strategy after restart. Delete, context menus, shortcuts, other platforms and live Altium comparison remain unverified. [Differences and limits](batch-routing.md#strategy-editor-and-diagnosis).

**V15 · Linux X11 · 2026-12-22** · [Public references](retro-v15-batch.md) · [Evidence](../verification/retro-v15-batch.md) · [DC-243–244](../plans/deferred-capabilities.md)

- **Design result.** Analysis estimated 24 pressure cells without materializing routes. Seven retry entries accepted and eight rejected.
- **Interaction.** See V15 account of strategy editing, evidence and unverified paths.

### W08-57

**Placement-only optimization** · Linux X11 (Xvfb), 2026-12-17. [Advanced placement](https://www.altium.com/documentation/altium-designer/pcb/placing-components/advanced-tools) and [placement rules](https://www.altium.com/documentation/altium-designer/pcb-placement-rules).

- **Design result.** On a six-lane test copy Analyze considered eight positions for J1. Apply placement and Save All moved its origin from 5 to 6 mm on X. Reopening the manifest confirmed 234 mm of airwires, six opens, zero tracks and zero vias. Engine tests independently cover rotation, rooms, locks, invalid distance limits, rigid group refusal and recovery of an independent legal move.
- **Interaction.** Opened Route → Auto Route → All… → Globally Optimized Main, checked Optimize placement and J1, clicked Analyze, reviewed the marked trial, green arrow, proposed pads and delta, scrolled to Apply placement and saved. This combined entry extends the reference. Selection reuse, grouping, proximity editor, context menu, alternate keys, other platforms and live comparison remain unverified.

**V16 · Linux X11 · 2026-12-22** · [Public references](retro-v16-optimization.md) · [Evidence](../verification/retro-v16-optimization.md).

- **Design result.** J1 moved 5 to 6 mm with no new copper and six opens. Rejected 49 and 10001 µm, accepted 50 and 10000 µm. Attached Dual parts remained fixed.
- **Interaction.** Route → Auto Route → All, Global, Optimize placement, checked J1, Analyze, Apply placement, Ctrl+Z.

### W08-58

**Joint comparison and propagation** · Linux X11 (Xvfb), 2026-12-17. [Situs](https://www.altium.com/documentation/altium-designer/pcb/routing/situs-topological-autorouter) and [placement workflow](https://www.altium.com/documentation/altium-designer/pcb/placing-components/advanced-tools).

- **Design result.** On the same generated layout the original and trial both connected all six with no vias. The selected trial saved 6 mm of copper. Reopened after Undo, Redo and Save All with zero opens and findings. MCP exercised global placement and batch replay on the via barrier with a stale replay refusal and four independently parsed drill hits. Tests cover resurvey, reservations and a rejected refinement. See [benchmark](../benchmarks/batch-routing.md#placement-comparison).
- **Interaction.** In All, enabled the global placement option, saw Reserve scarce channels checked, checked J1 and clicked Route All in Scope. Reviewed both totals and the preview on the PCB, clicked Apply placement and routes, used Ctrl+Z and Ctrl+Y, then Save All. Combined placement and routing is a Copperfold extension. Partial acceptance, pause and cancellation in this combined dialog, context menu, alternate keys, other platforms and live comparison remain unverified. [Scope and limitations](batch-routing.md#placement-and-routing).

**V16 · Linux X11 · 2026-12-22** · [Public references](retro-v16-optimization.md) · [Evidence](../verification/retro-v16-optimization.md).

- **Design result.** Joint application moved J1 and completed six lanes in 234 mm on Inner 1, zero vias. Save and reopen matched attached board. Top-only trial used 339.72 mm.
- **Interaction.** Reviewed both estimates and applied together. Ctrl+Z restored six opens and the initial position. Ctrl+Y restored both. MCP paused, resumed, stopped and accepted a partial result.

### W08-59

**Declare interchangeability** · Linux X11 (Xvfb), 2026-12-17. [Altium swap groups](https://www.altium.com/documentation/altium-designer/sch-pcb/swapping-pins-pairs-parts).

- **Design result.** On a disposable crossed.edaproj, J1 inherited no groups. An override grouped A1 and D1 and left B1 and C1 blank. After Save All and reopen the schematic retained both assignments, the board retained enablement and the accepted mapping offered no further eligible improvement. Engine tests cover library inheritance, a blank instance exclusion, restoration, pair exchange and part sequence mismatch. MCP set library defaults and PCB enablement.
- **Interaction.** Opened Tools → Configure Pin Swapping in the schematic, used Schematic, cleared Inherit library groups, entered matching group IDs and applied. From the PCB Tools menu reopened the dialog and checked Enable in PCB on PCB. The Library tab substitutes for the separate reference library editor entry. Library, multipart, pair controls, context menus, shortcuts and other platforms unverified visually.

**V16 · Linux X11 · 2026-12-22** · [Public references](retro-v16-optimization.md) · [Evidence](../verification/retro-v16-optimization.md).

- **Design result.** J1 A1/D1 grouped with B1/C1 excluded. J2 remained 0/4. Device enabled separately.
- **Interaction.** Schematic Tools, Components double-click, occurrence override, multi-select and right-click assignment, rename, Stay then Save on tab switch. See evidence for alternate entries.

### W08-60

**Review optimized assignments** · Linux X11 (Xvfb), 2026-12-17. [Altium automatic pin/net optimizer](https://www.altium.com/documentation/altium-designer/sch-pcb/swapping-pins-pairs-parts).

- **Design result.** Two separately approved exchanges on a crossed four-signal fixture reduced estimated crossings from six to one to zero. The first mapping survived save/reopen. MCP repeated discovery after each change and rejected stale application. The engine applied four straight top-layer routes without vias, reopened clean and checked ECO after swaps. [Reproduction and remaining work](../plans/routing-after-0.5.md).
- **Interaction.** Used Optimize → Find improvements, inspected old and proposed pad nets, checked Apply was disabled before review, confirmed and applied. Reopened, added the second group and verified the revised estimated 164 to 160 mm and one to zero crossings. Exercised Ctrl+Z, Ctrl+Y and Save All. The preview ranks airwires only. Partial escape reassignment, alternate entries and other platforms remain unverified. No live reference comparison.

**V16 · Linux X11 · 2026-12-22** · [Public references](retro-v16-optimization.md) · [Evidence](../verification/retro-v16-optimization.md).

- **Design result.** J1 six crossings to one to zero. Four straight top-layer tracks, no vias, clean DRC and ECO. Pair reassignment, history and reopen exercised separately.
- **Interaction.** PCB Tools → Pin/Part Swapping → Automatic Pin/Net Optimizer. Confirmed proposed pins and metrics before Apply. MCP refused changed and stale approvals. Escaped reassignment deferred DC-245.

### W09-01

**Find open-ended PCB stubs** · Linux, 2026-12-16. [Manufacturing rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/manufacturing) and [board verification](https://www.altium.com/documentation/altium-designer/tutorial/verifying-board-design), public documentation.

- **Design result.** A 2 mm VIN12 stub on a copy of routed Power IO passed the old continuity check. Desktop and attached MCP now report one Net Antennae violation. Deletion and save restored the exact original 35 tracks and eight vias, with clean DRC. Tests cover a width boundary across records, via termination, bottom-side continuation and pour contacts, bent and isolated tracks, tolerance equality, ECO transfer, reopen and the fabrication report.
- **Interaction.** Tools → Design Rule Check → Run Design Rule Check, select the finding in Messages, inspect Measured 2 mm and Required 0 mm, then Locate violation zooms to and selects the stub. Disabling Net Antennae removed it from the batch report and re-enabling restored it. Used Delete and Run DRC to verify recovery. Alternate keyboard and context entry, editing the new limit in the desktop and online checking are unverified.

### W14-01

**Find and isolate the working layer** · **Verified on Linux for two copper layers**, 2026-12-02. The bottom canvas tabs select the working layer. View Configuration removed and restored the Top tab. Enabling all three single-layer modes and pressing `Shift+S` cycled Hide, Gray Scale, Monochrome and Multilayer on Power IO. [Linux walkthrough](../verification/panel-workspace/README.md) · [Altium layer tabs and display modes](https://www.altium.com/documentation/altium-designer/pcb/your-view-of-the-board)

### W14-02

**Choose overlapping PCB objects** · **Verified on Linux for the Power IO crossing**, 2026-12-02. At (42.42, 13.08) mm the popup offered the IO_IN Top track and GND Bottom track. Each led to matching Track Properties. With the popup disabled, repeated `Shift+Tab` selected Top, Bottom and Top at the same pointer position. Hiding Top left the Bottom track selectable. Board Properties exposes type filters and the popup preference. [Linux walkthrough](../verification/panel-workspace/README.md) · [Altium preferences](https://www.altium.com/documentation/altium-designer/preferences/pcb-editor) · [Selection commands](https://www.altium.com/documentation/altium-designer/pcb/placement-editing-techniques)

### W14-03

**Read the silkscreen where copper crosses it** · **Verified on Linux**, 2026-12-02. On Power IO the horizontal bottom-layer trace near J1 previously painted over the F1 designator. Before/after desktop captures at the same zoom confirmed that the letters now draw over the blue trace. Selecting the long J2–U2 track and dragging it also left legend strokes visible over the yellow selection and amber drag preview. Altium documents adjustable layer order. Copperfold uses a fixed order and currently displays designators and footprint outlines. User-adjustable drawing order and optional component comment/value text remain open. [Power IO desktop capture](../verification/power-io-overlay-order.png) · [Altium display preferences](https://www.altium.com/documentation/altium-designer/preferences/pcb-editor) · [Altium designator and comment strings](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint)

## Implementation evidence, 2026-11-28

On Linux, `cargo test --workspace` passes native round-trip, optional-extension, save-intent, reference-board, ECO rename, footprint update with local route impact, constraint transfer and persisted PCB rules, partial ECO, explicit crossing junction, DRC track-width and outline-crossing cases, output-job settings, two-layer route undo, revision/undo, and two-process attachment tests. `cargo clippy --workspace --all-targets -- -D warnings` passes. `scripts/smoke_mcp.py` starts the real stdio server, discovers 25 tools, commits a constraint edit, rejects its stale replay and a stale object cursor, then saves. A CLI copy of the fixture accepts an ECO, saves, reopens, and reports no pending rows. The desktop starts without an immediate error, but its full board journey has not been completed and recorded. No live Altium interaction comparison has been performed. Windows and macOS CI jobs are configured but have not run in this workspace.

The [Linux native-file benchmark](../benchmarks/reference-machine.md) saved 500,000 track records in 0.712 seconds, reopened them in 0.258 seconds, and completed a byte-stable no-edit Save All in 0.452 seconds on a Core i9-12900K release build and NVMe SSD. The kernel cache was not cleared. Mixed-object and cross-platform scale evidence is still pending.

The workspace shell was updated on 2026-11-28 against the public Altium panel, project-document, and Output Job documentation linked in W10–W11. The code builds, passes workspace tests, and passes Clippy with warnings denied on Linux. Its GUI layout and gestures still need an internal desktop walkthrough against the documented specification. Live Altium comparison requires the separate [reference-use gate](reference-provenance.md).

The checked-in native fixture bytes are now pinned by `fixtures/power_io/SHA256SUMS` and directly reopened in a no-edit byte-stability test. `scripts/verify_outputs.py` parsed an unrouted post-ECO export with gerbonara 1.6.3, checked six Gerbers, 11 plated holes, board-outline extent, and output hashes. The exporter now declares the NC drill coordinate format explicitly. This is selected output evidence, not the complete board-journey or fabrication-geometry gate.

The navigation controls added on 2026-11-28 use the public Altium [document navigation](https://www.altium.com/documentation/altium-designer/navigating-document), [validation](https://www.altium.com/documentation/altium-designer/schematic/design-validation), and [PCB violation](https://www.altium.com/documentation/altium-designer/pcb/drc/interrogating-resolving-design-violations) references checked that day. Camera anchoring, pan, component hit testing, and post-ECO pad location have unit evidence. The [desktop source audit](../verification/desktop-2026-11-28.md) distinguishes these code paths from visually verified behavior and lists the journey blockers.

The continuation on 2026-11-28 used public Altium [opening](https://www.altium.com/documentation/altium-designer/opening-projects-documents), [saving](https://www.altium.com/documentation/altium-designer/saving-projects-documents), [capture](https://www.altium.com/documentation/altium-designer/tutorial/capturing-schematic), and [placement/routing](https://www.altium.com/documentation/altium-designer/tutorial/component-placement-routing-board) references. The code and fixture tests establish pin-accurate rotation/snap and connection-line recalculation during a provisional PCB move. File-picker and keyboard gestures await a visible desktop walkthrough. The one-project switching/save behavior is a recorded first-slice departure that prevents side-by-side project work and discarding edits at switch time.

The [static desktop screenshot](../verification/desktop-power-io-2026-11-28.png) exposed and then verified the repair of a blank canvas: the camera had fitted an editor rectangle extending under Properties. The final 1280 × 800 screenshot shows all 17 Power IO schematic parts with their pin leads and net labels inside the visible canvas. A regression test fixes the observed clip dimensions. File-picker, keyboard, ECO, routing, checks, and output interactions still await a desktop walkthrough. No Altium experiential parity is claimed.

The [desktop walkthrough attempt](../verification/desktop-2026-11-28.md) launched a copy of the checked-in project and verified session attachment, but desktop observation/control was unavailable. No GUI journey step was marked complete from that attempt.

The later [isolated interactive desktop journey](../verification/desktop-journey-2026-11-28.md), also dated 2026-11-28 in the project's local time zone, supersedes the earlier source-only GUI status in the paragraphs above. One disposable Power IO project reached ERC recovery, 24-row ECO execution, two footprint placements, one manual track, DRC, Save All/reopen, and Output Job generation through the desktop. Six generated Gerbers and 11 plated drills parsed independently, including one routed top-copper track. Forty DRC findings and `validation_failed` remain because 15 components were not placed and most nets were not routed. This is first-slice partial-workflow evidence, not a completed board or Altium experiential comparison. Public Altium [capture](https://www.altium.com/documentation/altium-designer/tutorial/capturing-schematic), [wire editing](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity), [placement/routing](https://www.altium.com/documentation/altium-designer/tutorial/component-placement-routing-board), and [output jobs](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs) were checked 2026-11-28; the [reference-use boundary](reference-provenance.md) still applies.

## Routed-fixture milestone, 2026-11-29

The [separate routed Power IO fixture](../../fixtures/power_io_routed) closes the golden native geometry and output-parser gaps without changing the original ECO starter. It has 17 placed components, 35 pads, seven connected nets, 35 tracks, and eight vias. Reopen and no-edit save keep PCB bytes stable; ERC and DRC return zero findings. `scripts/verify_outputs.py` independently parsed its six Gerbers and 19 plated holes and verified all manifest hashes. The [isolated desktop check](../verification/desktop-routed-2026-11-29.md) opened the routed board, showed vias, copper layers and a selected net, ran a clean DRC, generated a `passed` Output Job, saved, and reopened. This establishes a complete *board state and desktop inspection/output path*, not a full human placement and manual-routing pass from the empty board. The public Altium [view configuration](https://www.altium.com/documentation/altium-designer/pcb), [connectivity](https://www.altium.com/documentation/altium-designer/pcb/understanding-connectivity), [pads/vias](https://www.altium.com/documentation/altium-designer/pcb/pads-vias), [validation](https://www.altium.com/documentation/altium-designer/schematic/design-validation), and [DRC](https://www.altium.com/documentation/altium-designer/tutorial/verifying-board-design) references were checked 2026-11-29. No licensed Altium product or output was used.

## Layout and corner continuation, 2026-11-29

The project-owned Power IO schematic was relaid out as a left-to-right power chain with a lower I/O block. Its 28 wires are horizontal/vertical, ERC is clean, and the seven-net oracle is unchanged. A 1280 × 800 isolated desktop screenshot records the new rendering. Schematic wire preview/commit uses right-angle bends, and a moved pin's attached segments retain right-angle geometry; arbitrary branch reflow remains open. These decisions use Altium's [schematic placement/editing reference](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques) and [readability guidance](https://resources.altium.com/p/creating-elegant-and-readable-schematics), checked 2026-11-29. The exact fixture layout is a project engineering inference.

PCB Interactive Routing now has a Track 45 default and a Track 90 selection, with Spacebar corner direction and Shift+Spacebar style selection. The rebuilt routed fixture has 35 tracks and eight vias; every track segment is horizontal, vertical, or 45 degrees. ERC/DRC remain clean, and gerbonara 1.6.3 parses its six Gerbers, 144 top-copper objects, 41 bottom-copper objects, and 19 plated holes. The isolated GUI generated another `passed` output set whose Gerber/drill bytes match the checked-in set. [Desktop evidence](../verification/desktop-routed-2026-11-29.md) and [Altium's interactive routing reference](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) were checked 2026-11-29. Obstacle-aware walkaround/push, glossing, arcs, and Any Angle remain open; the current corner implementation does not establish Altium interactive-router parity. Connection lines are logical net indicators and do not use track-angle rules.

The separate [schematic component-move check](../verification/desktop-schematic-move-2026-11-29.md) used the visible Power IO editor on an isolated Linux display. F1 and U1 diagonal moves retained orthogonal pin wires and returned zero ERC findings. A move-out-and-back engine test found redundant detours; connectivity-guarded collinear cleanup now restores exact original wire geometry in that test, and the second desktop pass visibly returned U1 to its starting path. This still does not prove Altium-like reflow around obstacles, clean branch movement, or complex drawing readability. The public [schematic editing reference](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques) was checked 2026-11-29; no licensed Altium observation was used.

The [J3 full-height move](../verification/desktop-j3-fanout-2026-11-29.md) exposed overlapping different-net wires under endpoint-only orthogonal bends. The shared engine now assigns distinct ordered fanout lanes to parallel pins on one side and rejects a move that changes compiled net membership. The regression covers upward, partial-return, downward, and full-return moves; the final wire vertices match the original. The isolated desktop showed the separated lanes, returned drawing, and clean ERC. Labels still crowd the moved fanout, and general obstacle/branch-aware Manhattan repathing is unresolved. The Altium [Drag Orthogonal reference](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques) was checked 2026-11-29. This is a narrower implemented behavior than Altium's interactive drag modes.

The [schematic grid and light-sheet check](../verification/desktop-schematic-grid-2026-11-29.md) exercised visible dots, the grid toggle, 0.5 and 1 mm snap, J3 fanout on both intervals, and clean ERC on an isolated desktop. A second disposable project saved a 1 mm hidden-grid setting and reopened with both values restored; switching to PCB and back retained them. Native round-trip and undo tests cover sheet settings, and the frozen default-grid fixture remains byte-stable on a no-edit save. Pointer snap, dots, and generated fanout share one native-coordinate lattice. The current MCP smoke discovers 30 tools, including `eda.schematic_set_grid`, and passes its mutation, stale-revision, and save checks. Altium's [document grid reference](https://www.altium.com/documentation/altium-designer/schematic/setting-up-document) and [capture tutorial](https://www.altium.com/documentation/altium-designer/tutorial/capturing-schematic) were checked 2026-11-29. Separate visible/electrical grid settings and exact Altium visual defaults remain open.

The [connected drag and wire correction check](../verification/desktop-schematic-drag-2026-11-29.md) moved J3, nudged it one grid with `Ctrl+Right`, dragged a selected IO_IN wire segment into an orthogonal four-vertex jog, ran attached ERC with zero findings, and undid the edit back to two vertices. A further visible endpoint drag made a three-vertex right-angle path with clean ERC. Engine regressions cover label-clearance fanout, exact return, rejection of a net-changing component or branched-wire move without mutation, and orthogonal vertex motion. Shared first-slice wire creation and vertex updates now reject diagonal edges. A minimum Properties width held the canvas steady across selection changes during the second isolated pass. The current MCP smoke now discovers 31 tools, including `eda.schematic_move_wire_segment`. Public Altium [schematic editing](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques) and [circuit connectivity](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity) references were checked 2026-11-29. Automatic label display-side choice is a provisional rendering inference, not observed Altium behavior. General obstacle and multi-branch reflow remain open.

## Zoom and schematic grid continuation, 2026-11-30

The [isolated desktop zoom check](../verification/desktop-zoom-2026-11-30.md) exercised the tab-row `+`, `−`, and Fit controls, **View » Zoom In**, separate schematic/PCB cameras, and adaptive schematic dot density on a disposable routed Power IO copy. The schematic returned to its starting layout after Zoom In then Zoom Out; two additional Zoom Out actions retained a legible dot grid and the same 0.50 mm snap setting. The PCB control zoomed its routed board independently. Unit tests cover off-center camera round trip and 1/2/5 dot display strides. Ctrl+wheel handling remains in code, but this isolated driver delivered wheel events without the Ctrl modifier and did not verify that gesture visually. Altium's public [document navigation](https://www.altium.com/documentation/altium-designer/navigating-document) and [schematic grid setup](https://www.altium.com/documentation/altium-designer/schematic/setting-up-document) were checked 2026-11-30. Zoom Last, sheet-extents Fit Document, separate visible-grid spacing, and exact Altium dot appearance remain open; no Altium experiential parity is claimed.

## Gate 4 desktop acceptance, 2026-11-30

The complete Linux Power IO pass connects W02, W04 and W06–W10 in one desktop project. The driver used GUI gestures for footprint correction, schematic editing, ECO review, placement, routing, DRC, save/reopen and fabrication output. It followed reference geometry. The saved project, screenshots, pass conditions and CAM results are in the [acceptance record](../verification/gate4-power-io/README.md).

W07–W10 copper geometry check, 2026-11-30. A copy of the Gate 4 desktop board now has rounded SMD lands and 70 centerline segments after glossing, down from 124. It passed DRC and CAM parsing with 19 plated holes. The separately updated routed golden board has 69 segments, 101 top-copper objects and 30 bottom-copper objects. Gerbonara expanded each of its 19 rounded pad flashes on both top copper and top mask and checked the arc radii and positions. [Desktop detail](../verification/desktop-copper-detail-2026-11-30.png) · [UI behavior and reference](ui.md#pcb-copper-corners-and-trace-cleanup-2026-11-30)

2026-12-01, W01/W02/W08/W11–W13. The Linux desktop opened a user-selected reconstruction from an interrupted two-document save. At 150% scaling the team tested the splitter, text focus, drag/undo, route preview/cancel and native project picker. A second process attached to the visible owner for DRC and Save All, then reopened with a fresh session ID. The Windows package and Mac cross-target checks have separate evidence statuses. [Gate 6 walkthrough and platform matrix](../verification/gate6/README.md)

## External component library, 2026-12-01

W02/W06. An isolated Linux desktop imported BC817 from the pinned LibrePCB sample, placed Q1 with transistor artwork, validated the Add Q1 ECO and executed it. The PCB showed three SOT23 pads. Save All attached to the visible owner. Rust tests also remove the external library before save/reopen, place the transistor from native definitions, verify all three bindings, execute the ECO and reopen the board. A second test provider exercises the same transaction. [Schematic capture](../verification/library-import/bc817-schematic.png) · [PCB after ECO](../verification/library-import/bc817-pcb.png) · [Adapter tests](../../crates/eda-engine/tests/library_import.rs)

A read-only preview of all 129 devices in upstream LibrePCB Base at the fixture revision resolved 47. The other 82 reported an unsupported footprint choice (44), pad geometry (31), mask or paste graphics (5), unconnected pad (1), or symbol variant choice (1). This measures reader coverage for that snapshot. The two checked-in devices have individual regression assertions. [Supported import profile and public reference](library-import.md) · [Source revision](../../fixtures/libraries/README.md)

A CLI search for BC817 from `official:base` downloaded and verified the upstream records into an empty Linux user cache. Reimport from that cache into the reopened desktop test project returned no transaction. The online and local sources resolved identical native definitions.

The desktop also searched the cached official source and displayed the same BC817 mapping. The separate Windows x64 release archive `dist/eda2-library-preview-windows-x64.zip` passed PE and archive integrity checks on Linux. Native Windows and macOS runs of the importer remain pending. [Official source preview](../verification/library-import/bc817-preview.png)

**2026-12-01 · Catalog Power IO board.** W02 used the desktop catalog to select an alternate LED, highlight its cathode, place it and undo. W06 and W08 used Update PCB and manually routed all four fixture nets in the desktop. A second pass changed the routed resistor from density B to A through schematic Properties and a second ECO. Both pad identities and all net memberships survived. W04, W09 and W10 produced clean checks and nine byte-identical desktop, CLI and MCP output files. Independent CAM parsing checked both copper layers and six plated holes. Save All and a fresh Linux desktop open with an empty source cache retained four tracks, clean checks and an empty ECO. The initial circuit and numeric PCB placements were prepared through the shared session. [Evidence, screenshots and rerun instructions](../verification/catalog-power-io/README.md)

**2026-12-02 · W08, existing copper.** In a fresh Linux desktop session on a disposable catalog board, clicking the +5V rail selected the track and showed its net, top layer and 0.500 mm width. A perpendicular drag added two 45° shoulders, retained both through-hole connections and left DRC clear. Ctrl+Z restored the original vertices. Dragging onto the lower pad row was rejected. Escape canceled a legal preview before release. Readback confirmed all four original tracks after each recovery gesture. This run used the clearance-only slide mode. [Legal slide](../verification/catalog-power-io/track-slide.png) · [Rejected drag](../verification/catalog-power-io/track-blocked.png)

**2026-12-02 · W08, Push Obstacles.** On a disposable copy of the catalog board, the Linux PCB editor slid LED_A toward the +5V rail and displaced both track centers with the original terminal positions. Readback showed clean DRC and one undo restored all four original paths. Disabling push or sliding the rail through the fixed pad row prevented the edit. A second desktop pass drew an additional LED_A connection through the rail corridor and verified that the amber preview corresponded to a displaced +5V track, a clean DRC and one-step undo. Engine tests also cover propagation through a third track, opposite-layer immunity, save/reopen and a route with two new vias. [Slide](../verification/catalog-power-io/shove-slide.png) · [New-route preview](../verification/catalog-power-io/shove-route-preview.png)

**2026-12-02 · W07/W08, PCB working area and grid.** The Linux desktop displayed the catalog board against a separate light workspace with origin-aligned grid dots. A zoomed view preserved the board-relative grid. Tests check a concave outline in both winding directions and metric and imperial snap coordinates on a panned, Y-up PCB view. [PCB desktop](../verification/catalog-power-io/pcb-grid.png)

2026-12-02, W01/W02/W11. Power IO opens on its stored sheet size. Border double-click opens Document Options, and save/reopen preserves page geometry, zones and title data. User-level wheel mappings and new-sheet defaults survived restart. A subsequent local project used portrait paper while the edited Power IO document retained its landscape format. The current subset supplies one built-in title-block design. Linked template authoring and updates remain open. [Sheet, zones and Preferences evidence](../verification/sheet-options/README.md)

**2026-12-03 · W01, W02, W07, W11 and W14.** The desktop kept tree focus independent of the active drawing. The routed fixture exercised enclosure and crossing selection, type filters, Properties for selected components and tracks, Ctrl+S, Cancel and Discard. A fresh session retained exactly the chosen board edits. Child text selection, arbitrary multi-object geometry edits and Find Similar Objects remain open. [Screenshots and fixture results](../verification/document-selection/README.md)

**2026-12-03 · W02–W04, net label repair.** Linux Power IO exercised placement, Tab to name, floating-label diagnosis, dragging the anchor onto VIN12, delete/undo and save/reopen. The repaired label preserved its identity, cleared ERC and introduced no ECO rows. [Desktop evidence](../verification/power-io-repair/README.md#repair-a-floating-net-label)

**2026-12-03 · W02/W07, follow a component between drawings.** Jumping from schematic U1 selected its footprint at (17, 18) mm. Jumping back selected U1 and exposed its LM7805CT/NOPB value and footprint in schematic Properties. The session stayed at revision zero. [Power IO desktop capture](../verification/power-io-workflows/probe-pcb.png)

**2026-12-03 · W02/W07/W14, jump to a designator, pad or coordinate.** In the routed PCB, entering u2-3 located and selected pad 3. Properties identified GND. A second jump to (25, 15) mm centered the coordinate ring and cleared the selection. Both operations left revision zero. [Power IO desktop capture](../verification/power-io-workflows/jump-pad.png)

**2026-12-03 · W02/W07/W14, inspect a selection and recover the previous view.** On the complete schematic sheet, Z » Selected Objects fitted U1 and its pin tips. Z » Zoom Last restored the original page frame with U1 still selected. The document remained clean. [Power IO desktop capture](../verification/power-io-workflows/zoom-selection.png)

**2026-12-03 · W02/W07/W14, find and edit similar objects.** Starting from C1 and requiring the same footprint matched C1, C2 and C3. Applying 220n in Properties changed precisely those three values in the shared schematic. One Undo restored the original values. [Power IO desktop capture](../verification/power-io-workflows/similar-matches.png)

**2026-12-03 · W08/W14, inspect a routed net and its terminals.** Selecting IO_IN reported three pads, two tracks, zero vias and 16.061 mm of planar track. Selecting J3-3 centered the terminal. Select Tracks then exposed both 0.25 mm tracks together in Properties. [Power IO desktop capture](../verification/power-io-workflows/io-tracks.png)

**2026-12-03 · W08, un-route one logical net across copper layers.** Picking U1’s ground pad previewed 18 tracks and eight vias. The click opened GND. Session readback matched every other track, pad, net and component to the baseline. One desktop Undo restored every original track and via. [Power IO desktop capture](../verification/power-io-workflows/unroute-gnd.png)

**2026-12-03 · W02/W03/W04, trace a schematic net between its pins.** Alt-clicking the IO_IN wire at TP4 highlighted both separated drawing regions. Navigator listed J3-3, TP4-1 and U2-2. Following J3-3 centered the IO_IN pin beside J3’s other three nets. [Power IO desktop capture](../verification/power-io-workflows/navigator-pin.png)

**2026-12-03 · W05/W06/W09, set and release a net-specific width constraint.** The +5V override showed 0.60 mm on the source and 0.50 mm applied until ECO execution. DRC then reported seven narrow tracks. Use Inherited Width, save and a second ECO restored the original rule, zero findings and an empty ECO. [Power IO desktop capture](../verification/power-io-workflows/rule-after.png)

**2026-12-03 · W06/W12, review and complete a partial engineering change order.** A third test-point rename arrived while two rows were open. The stale dialog disabled execution. After refresh, executing two checked renames left TP40 skipped. Refresh and execution transferred the remaining rename. Save All left no further ECO rows and DRC was clean. [Power IO desktop capture](../verification/power-io-workflows/eco-result.png)

**2026-12-03 · W11, save and recall a desktop panel layout.** With both docks collapsed to edge tabs, Save Layout As stored capture. Restore Default Layout reopened Projects on the left. Selecting capture restored the wider schematic canvas, and a fresh desktop process reopened with both edge strips. Project data stayed clean. [Power IO desktop capture](../verification/power-io-workflows/layout-reopen.png)

**2026-12-03 · W02/W07, place components at exact coordinates.** The Linux desktop moved routed TP4 from (42, 8) to (42, 8.5) mm with Connected Tracks. DRC returned zero findings. [Power IO desktop capture](../verification/power-io-editing/tp4-position.png)

**2026-12-03 · W08/W14, inspect and resize a routed via.** At (24.5, 20) mm the desktop changed a GND via from 0.60/0.30 to 0.70/0.35 mm. The board retained connectivity and passed DRC. [Power IO desktop capture](../verification/power-io-editing/via-resized.png)

**2026-12-03 · W07/W09/W14, measure pcb distances between snapped points.** On Power IO, the two through-hole pads of J1 measured 2.540 mm apart vertically. Moving the pointer after the second click preserved the reading. The project stayed at revision zero. [Power IO desktop capture](../verification/power-io-editing/measure-j1.png)

**2026-12-03 · W07/W09/W10, place and revise nonplated mounting holes.** The desktop placed a 3.200 mm hole at (3, 3) mm. DRC stayed clear. The attached export produced one T01C3.200 hit at X0003000Y0003000 in nonplated.drl. [Power IO desktop capture](../verification/power-io-editing/mounting-hole.png)

**2026-12-03 · W07/W14, locate board components by value or footprint.** Searching for 7805 located U1. With Component comments enabled the selected footprint displayed LM7805CT/NOPB on the board and its neighbors showed their own values. The project stayed clean. [Power IO desktop capture](../verification/power-io-editing/assembly-u1.png)

**2026-12-03 · W10, generate reference-coordinate pick and place files.** Enabled Pick and Place in the desktop and generated a passed set containing 17 placement rows. J1 recorded 2.999999 mm, 11.999999 mm, 90 degrees and Top. An attached MCP client disabled the output on the same running session. [Power IO desktop capture](../verification/power-io-editing/pick-place.png)

**2026-12-03 · W10, preview and generate the project bill of materials.** Added a second instance of the C1 library component as C4 to the disposable schematic. The preview and new CSV both showed quantity two for C1 and C4, with 18 schematic parts and 17 PCB placements. [Power IO desktop capture](../verification/power-io-editing/bom-table.png)

**2026-12-03 · W10, inspect and verify generated output files in the desktop.** Opened the 262-byte outline Gerber from the generated set. It matched the manifest. Changed the case of seven characters on disk and used Recheck File. The desktop flagged the mismatch despite the unchanged length. [Power IO desktop capture](../verification/power-io-editing/inspect-changed.png)

**2026-12-03 · W02/W07, cross-probe schematic pins and board pads in both directions.** Probed J3 pin 3 from schematic Properties, found the IO_IN pad selected on the PCB, and returned to the exact J3 input pin by clicking the pad's Cross Probe command. The project remained at revision zero. [Power IO desktop capture](../verification/power-io-editing/probe-return.png)

**2026-12-03 · W03, move or remove explicit schematic junctions.** Placed and selected an explicit junction near J3, moved it to X = 150 mm, deleted it and used Undo. Session readback confirmed the junction count went from nine to eight and back to nine. A crossing-wire regression checked that both move and delete separate the two nets and undo rejoins them. [Power IO desktop capture](../verification/power-io-editing/junction-moved.png)

**2026-12-03 · W04, locate and repair conflicting names on a compiled net.** Added 12V_INPUT to VIN12. Messages reported one conflict with both label names. Selected the new label from Messages, deleted it and reran validation. The desktop and attached session reported zero findings. [Power IO desktop capture](../verification/power-io-editing/erc-alias.png)

**2026-12-03 · W04, configure schematic error reporting per project.** Changed Nets with multiple names from Error to Warning in Project Options and reran the seeded conflict. Messages and MCP both reported a warning. A scoped project save recorded the override in the native manifest. [Power IO desktop capture](../verification/power-io-editing/erc-warning.png)

**2026-12-03 · W02/W04/W06, review and apply schematic reference annotation.** Seeded a duplicate C1 and unset C?. The default proposal touched only C?. Selecting Reset duplicate designators offered two changes. Accept restored C1, C2 and C3 with zero ERC findings. [Power IO desktop capture](../verification/power-io-editing/annotate-proposal.png)

**2026-12-03 · W03, edit schematic wire vertices in a coordinate grid.** Inserted a vertex into the IO_IN wire at J3. Apply was disabled for the duplicate point and enabled at X = 164 mm. Session readback showed three vertices on the same horizontal line and ERC stayed clear. [Power IO desktop capture](../verification/power-io-editing/wire-revised.png)

**2026-12-03 · W03, cut an interior gap with the schematic break wire tool.** Cut the IO_IN wire on a 0.5 mm snap grid. Session geometry showed the two ends 393700 native units apart (1 mm) on the original row. The wire count changed from 28 to 29. One desktop Undo restored 28 wires. [Power IO desktop capture](../verification/power-io-editing/wire-cut.png)

**2026-12-03 · W07/W09/W10, resize a rectangular pcb by dragging its edges.** Dragged the right edge of the routed Power IO board from 50 mm to 55 mm. DRC stayed clear and the newly exported outline Gerber contained the 55 mm edge at both Y = 0 and Y = 30 mm. [Power IO desktop capture](../verification/power-io-editing/shape-resized.png)

**2026-12-03 · W05/W09/W10, check drill spacing and mechanical hole edge clearance.** Applied the 0.25 mm drill-spacing constraint to the legacy Power IO copy and ran DRC in the desktop. It exposed four previously unreported pairs of GND vias. Two pairs are coincident, and two measure 0.20 mm. Locating a finding marked both overlapping vias at D2. Earlier clean results covered the earlier rule set. [Power IO desktop capture](../verification/power-io-editing/drilled-overlap.png)

**2026-12-03 · W09, browse pcb rule violations and locate offending copper.** Opened the panel from Panels, ran DRC, expanded the four hole-clearance findings and selected a pair. The board zoomed to U2 and the panel showed both GND vias, 0.200002 mm measured and 0.25 mm required. [Power IO desktop capture](../verification/power-io-editing/violation-detail.png)

**2026-12-03 · W08/W09/W10, remove exact duplicate vias and reuse existing layer transitions.** Removed two exact duplicates on the disposable routed board. DRC went from four drill-spacing findings to one, Undo restored four, and Redo returned to one. On this fixture only, changed the two remaining adjacent GND drills from 0.30 to 0.25 mm using the session API, retaining 0.60 mm lands. Batch DRC then passed. The original golden fixture retains its historical geometry. [Power IO desktop capture](../verification/power-io-editing/via-cleanup.png)

**2026-12-03 · W11/W12/W13, restore a retained design document into the live editor.** Restored PCB revision 47 in the desktop. The via count returned to eight and DRC reproduced the original four drill-spacing findings. The SHA-256 of the working PCB file stayed identical on disk. Undo returned to six vias and clean DRC. An integration test separately exercised schematic restoration, stale revision rejection, and Undo. [Power IO desktop capture](../verification/power-io-editing/board-history.png)

**2026-12-03 · W07/W09/W10 · Reshape a board corner.** Edit Board Shape supports snapped corner dragging on straight-edged perimeters. A crossing or collapsed perimeter is rejected. Rectangles retain their edge sliders. [Altium reference](https://www.altium.com/documentation/altium-designer/pcb/editing-polygonal-shaped-design-objects) · [Linux verification](../verification/power-io-layout/README.md#reshape-a-board-corner)

**2026-12-03 · W07/W10 · Insert and remove perimeter vertices.** Ctrl+drag an edge to insert a corner. Hold a corner and press Delete to remove it. Both edits validate the resulting perimeter. [Altium reference](https://www.altium.com/documentation/altium-designer/pcb/editing-polygonal-shaped-design-objects) · [Linux verification](../verification/power-io-layout/README.md#insert-and-remove-perimeter-vertices)

**2026-12-03 · W07/W10 · Redefine a board perimeter.** Design → Redefine Board Shape accepts snapped straight segments and closes the perimeter on right-click or Esc. Backspace retracts a vertex. Curved and paired corner placement remain open. [Altium reference](https://www.altium.com/documentation/altium-designer/pcb/defining-board-shape) · [Linux verification](../verification/power-io-layout/README.md#redefine-a-board-perimeter)

**2026-12-03 · W07/W09 · Move the board shape independently.** Design → Move Board Shape attaches the perimeter by the lower-left corner of its bounds. Click or Enter places it on the snap grid. In-flight rotation and mirroring remain open. [Altium reference](https://www.altium.com/documentation/altium-designer/pcb/defining-board-shape) · [Linux verification](../verification/power-io-layout/README.md#move-the-board-shape-independently)

**2026-12-03 · W07/W08/W10 · Move a routed board.** Design → Move Board translates the perimeter, on-board component references, track vertices, vias and mounting-hole centers in one transaction. A track with vertices on both sides of the perimeter blocks the move. [Altium reference](https://www.altium.com/documentation/altium-designer/pcb/defining-board-shape) · [Linux verification](../verification/power-io-layout/README.md#move-a-routed-board)

**2026-12-03 · W07/W10/W14 · Inspect board specifications and layer usage.** Reports and board Properties expose extents, polygon area, component and primitive counts, and planar track totals per copper layer. Copy Report captures the displayed figures. [Altium reference](https://www.altium.com/documentation/altium-designer/pcb/environment-setup) · [Linux verification](../verification/power-io-layout/README.md#inspect-board-specifications-and-layer-usage)

**2026-12-03 · W08/W14 · Follow routed nets from a board-wide report.** Netlist Status lists each net, pad and via counts, per-layer and total planar track lengths, with mm/mil switching, tabular copy and links back to highlighted copper. Vertical via travel is outside the current stack model. [Altium reference](https://www.altium.com/documentation/altium-designer/pcb/understanding-connectivity) · [Linux verification](../verification/power-io-layout/README.md#follow-routed-nets-from-a-board-wide-report)

**2026-12-03 · W08/W14 · Measure a selected copper path.** Reports → Measure Selected Objects sums selected track centerlines and breaks down the result by layer. Other selected objects are counted separately. The report supports mm and mil. [Altium reference](https://www.altium.com/documentation/altium-designer/pcb/measuring-distances) · [Linux verification](../verification/power-io-layout/README.md#measure-a-selected-copper-path)

**2026-12-03 · W09/W14 · Measure clearance between copper primitives.** Reports → Measure Primitives accepts two visible pads, vias or tracks and marks the minimum XY copper-surface separation using the rule engine geometry. A further click starts another pair. [Altium reference](https://www.altium.com/documentation/altium-designer/pcb/measuring-distances) · [Linux verification](../verification/power-io-layout/README.md#measure-clearance-between-copper-primitives)

**2026-12-03 · W08/W09/W14 · Select physically connected copper.** Edit → Select → Connected Copper or Ctrl+H picks a copper island by physical contact across intersecting layers, including plated transitions. Each track appears once regardless of segment count. [Altium reference](https://www.altium.com/documentation/altium-designer/editing-multiple-design-objects) · [Linux verification](../verification/power-io-layout/README.md#select-physically-connected-copper)

**2026-12-03 · W07/W09/W10 · Locate drilled features by hole size.** The PCB panel has separate Nets, Components and Hole Size Editor modes. Hole Size Editor groups circular drilled features by type and diameter and locates individual hits, including coincident vias. [Altium reference](https://www.altium.com/documentation/altium-designer/pcb/pads-vias) · [Linux verification](../verification/power-io-layout/README.md#locate-drilled-features-by-hole-size)

**2026-12-03 · W07/W09/W10 · Revise a via drill group.** Hole Size Editor can resize a group of through-via drills in one reversible edit. Each land must remain larger than its bore. Changes to the project invalidate an open proposal. [Altium reference](https://www.altium.com/documentation/altium-designer/pcb/pads-vias) · [Linux verification](../verification/power-io-layout/README.md#revise-a-via-drill-group)

**2026-12-03 · W05/W06/W09/W10 · Check plated annular rings.** A project minimum annular ring transfers by ECO and feeds batch DRC and the output report. It applies to supported concentric plated pads and vias. [Altium reference](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/manufacturing) · [Linux verification](../verification/power-io-layout/README.md#check-plated-annular-rings)

**2026-12-03 · W05/W06/W09/W10 · Check fabrication drill size limits.** Positive project minimum and maximum hole sizes cover plated pads, vias and nonplated holes. Both limits are inclusive and transfer by ECO. The source editor rejects an inverted interval. [Altium reference](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/manufacturing) · [Linux verification](../verification/power-io-layout/README.md#check-fabrication-drill-size-limits)

**2026-12-03 · W05/W06/W10 · Set solder mask expansion independently per side.** Project mask expansion rules reach the PCB via ECO. The Gerber writer applies the signed radial offset to supported apertures on the corresponding side. [Altium reference](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/mask) · [Linux verification](../verification/power-io-layout/README.md#set-solder-mask-expansion-independently-per-side)

**2026-12-03 · W05/W06/W09/W10 · Verify solder mask slivers on each side.** Batch DRC compares actual mask apertures on each side using the same signed expansion as Gerber export. Findings identify the side, both objects, minimum separation and location. [Altium reference](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/manufacturing) · [Linux verification](../verification/power-io-layout/README.md#verify-solder-mask-slivers-on-each-side)

**2026-12-03 · W09/W10/W14 · Inspect solder mask apertures on the PCB.** View Configuration can display top and bottom mask apertures independently as translucent fills with outlines. Their sizes follow the same applied rules used by Gerber and DRC. [Altium reference](https://www.altium.com/documentation/altium-designer/pcb/your-view-of-the-board) · [Linux verification](../verification/power-io-layout/README.md#inspect-solder-mask-apertures-on-the-pcb)

**2026-12-03 · W07/W08/W14 · Control connection lines by net or component.** The PCB Nets panel controls each net’s connection lines. View → Connections shows or hides the whole set or nets assigned to selected components. These controls change only the desktop view. [Altium reference](https://www.altium.com/documentation/altium-designer/pcb/understanding-connectivity) · [Linux verification](../verification/power-io-layout/README.md#control-connection-lines-by-net-or-component)

**2026-12-03 · W02/W03 · Show branching connections at schematic pins.** Sheet-local pin hotspots participate in derived junctions when pins and distinct wire arms form three or more connections. Plain two-terminal connections retain the pin hotspot. No manual junction is required. [Altium reference](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity) · [Linux verification](../verification/power-io-layout/README.md#show-branching-connections-at-schematic-pins)

**2026-12-03 · W11/W12/W13 · Identify and reverse an agent edit.** The desktop fetches undo/redo labels, origins and transaction IDs with the drawing revision. On Power IO, undoing and redoing an attached MCP change to J3 kept its original attribution. After a second agent change, desktop, CLI and MCP produced byte-identical fabrication sets. [Shared session contract](commands.md#undo-and-redo-attribution) · [Linux verification](../verification/power-io-layout/README.md#identify-and-reverse-an-agent-edit)

**2026-12-03 · W05/W06/W09/W10 · Prepare two-sided assembly artwork.** The Linux desktop switched on Top Paste and generated all nine Gerbers from Power IO. Gerbonara compared the desktop output against the saved board. A second board with R1 rotated and flipped produced 22 top stencil openings, two bottom openings and 28 bottom legend strokes. The independent NC check matched tool assignments, diameters, hit counts and travel. Rust regressions exercised signed expansion, facing-side isolation and three opt-in silkscreen checks. [Stencil in the running desktop](../verification/power-io-fabrication/stencil.png) · [Repeatable CAM checks](../../scripts/verify_outputs.py)

**2026-12-03 · W07/W09/W10/W11 · Correct a plotted designator.** The Linux desktop set R1’s local offset to (−1, 2.5) mm and its stroke to 0.25 mm, saved the PCB, and reopened the edited legend. Inspecting the plotted text exposed an inverted glyph in the earlier Gerber writer. Fresh exports now render top text upright and bottom text mirrored. The frozen historical Gerber retains its original scan direction. Independent CAM compared every stroke of a resized, rotated bottom R1. [Reopened board](../verification/power-io-fabrication/r1-legend.png)

**2026-12-03 · W07/W09/W10 · Override individual process apertures.** The desktop set R1-1 solder expansion to +0.12 mm and paste expansion to −0.10 mm. Independent CAM verification of a two-sided variant also covered two vias tented on opposite faces. The result contained 40 top and 20 bottom mask openings, with all 19 plated drill hits present. [Pad Properties](../verification/power-io-fabrication/pad-masks.png)

**2026-12-03 · W02/W07/W09/W10/W11/W14 · Select related objects and repair artwork.** In the Linux desktop, PCB List selected eight GND vias for top tenting. Logical GND selection found 37 objects, physical route selection stopped at the next terminal, and single-layer selection of the same route returned one bottom track. SCH List selected 11 GND labels and schematic connection selection located all three IO_IN pins. A single Properties edit on 17 footprint references resolved 16 text-width findings. The saved project produced 13 identical files across desktop, CLI and MCP. Independent CAM also exercised a rotated bottom-side R1 and opposite-face via tenting. Drill-only job persistence is covered by a native regression. [Twenty milestones, observations and remaining scope](../verification/power-io-fabrication/README.md)

**2026-12-03 · W02/W07/W10/W11/W12 · Release multiple populations of Power IO.** In the Linux desktop, the economy build omitted D2 and R1, and a copied build restored both and varied R1 to 4.7 kΩ. Cross-probing located R1 on the physical board. The saved economy OutJob showed 15 machine placements and generated 16 files including side-specific assembly drawings. Desktop, CLI and MCP matched byte for byte. An independent CAM pass matched the copper, mask, outline, legend and 19 plated holes at 0.001 mm. A regression covers a rotated bottom-side footprint and rejects unresolved placements. [Assembly contract](assembly-variants.md) · [Manager comparison](../verification/power-io-variants/economy-pair.png) · [Placement setup](../verification/power-io-variants/placement-mils.png)

**2026-12-03 · W02/W07/W10/W12/W14 · Inspect and release the same two populations with different stencils.** Selected Component Variations opened R1 from the drawing with its current comment. The Linux desktop reopened a pinned Output Job and generated 18 files for each population. The saved examples contain 20 top stencil openings and 15 machine placements for economy, and 24 openings and 17 placements for dim. Independent CAM, CSV and SVG readback matched the saved board. Each output set matched across desktop, CLI and MCP. The default 2D PCB view keeps every footprint visible. View Configuration can add a separate unfitted cross. [Milestone record, printable drawing and project copies](../verification/power-io-variants/README.md)

**W07/W09/W10 electrical test access, 2026-12-03.** Linux desktop exercised fabrication and assembly assignment, coverage review, locate, save and release on routed Power IO. Net coverage is side and stage specific. Probe equipment and populated-board physical access remain unverified. [Power IO evidence](../verification/power-io-test/README.md).

**W02/W07/W08 query-based inspection.** PCB Filter selected seven saved probe points after reopen. SCH Filter selected the three connectors. List Matches handed the exact PCB selection to the editable list. Expression tests and the Linux desktop exercise are recorded in [Power IO verification](../verification/power-io-test/README.md).

**W02/W07 batch placement.** Preview and apply component grid alignment in either editor. On the routed fixture the connected PCB snap passed DRC and the C2 schematic snap passed ERC. Distributing five PCB probe components exercised blocked connected drag, placement-only retry and one-step undo. [Linux evidence](../verification/power-io-test/README.md).

**W09/W10 drill review and bare-board netlist.** The Linux desktop exercised top/bottom review, tool selection, locate, and output generation. Independent electrical and drill parsers checked 43 records and 20 hits. Three adapters reproduced the same release. [Artifacts and procedure](../verification/power-io-test/README.md).

**W06/W07/W09/W10 probe rules and repair.** Declared project style and net usage rules, validated and executed both in a desktop ECO, reproduced and corrected a +5 V usage violation, then inspected eight marked fabrication sites. Physical body clearance and machine testing remain open. [Power IO evidence](../verification/power-io-test/README.md).

**2026-12-03 · W07/W09/W10/W11/W14 · Inspect and release reviewed probe coverage.** A reopened Power IO board showed eight fabrication sites and six assembly sites. The Linux desktop filtered to J2-1, copied its coordinates in mils for external readback and located it on copper. The 19-file package matched across desktop, CLI and MCP in the same session. Independent readback checked 43 electrical records, 20 drill hits, both stage assignments and all 14 coverage rows. The 50 milestones, including engine-only cases and remaining scope, are recorded in the [Power IO evidence ledger](../verification/power-io-test/README.md#milestones-and-evidence).

**2026-12-03 · W01/W02/W07/W08/W11/W14 · Edit with both drawings visible.** Both split directions, divider adjustment, Merge All and restoring a saved workspace were exercised in the Linux desktop. Probing J3-1 in either direction left the source active. D1 and R1 highlighted together across the split. The schematic run placed a rotated part after editing its value during placement. The PCB run identified the D1-C land blocking the J1–J2 rail, rejected that drag, accepted a clear slide and restored the original by Undo. The subsequent [W08-02 verification](#w08-02) covers the HugNPush case. A bottom-copper view highlighted IO_IN and returned to the previous layer view at the same zoom. [Walkthrough and screenshots](../verification/paired-editors/README.md)

**2026-12-03 · W03/W04 · Slide a labeled schematic segment.** Dragging the TP4–U2 wire up and down carried its interior IO_IN label. Both edits passed ERC. Undo restored the original positions, and save/reopen retained the accepted edit. A larger upward drag that touched U2-1 was rejected without advancing the revision. [Power IO verification](../verification/power-io-repair/README.md#slide-the-labeled-wire-from-tp4-to-u2)

**2026-12-04 · W03/W04 · Move a rail with four T-junctions.** The Linux desktop slid the U1–J2 +5V rail, carried C2/C3/R1/TP2 and the net label, and returned to exact baseline geometry. A rejected drag highlighted J2-2. The saved offset reopened with clean ERC. Multi-bend obstacle routing remains open. [Desktop evidence and regression](../verification/power-io-repair/README.md#drag-the-branched-5v-rail)

**2026-12-04 · W02/W03/W06/W07/W08/W09 · Insert a series resistor into routed Power IO.** On Linux, placing a rotated R2 cut the connector stub, Undo/Redo restored both states, and a validated ECO added R2 and split its nets. Two connection-level un-route picks, numeric placement and three manual routes completed the revision. The reopened board passed ERC/DRC with an empty ECO and preserved all unrelated copper. Initial wire extension and label edits used the attached session. Engine tests cover branches, active-layer pad selection, vias and ambiguous contacts. [Desktop evidence and revised project](../verification/series-resistor/README.md)

**2026-12-04 · W02/W03 · Read pin numbers on all four sides of a component.** In the Linux desktop, routed Power IO U2 showed pins 1, 2 and 4 above their horizontal leads. Pins 5 and 3 read bottom-to-top along the left of the vertical leads. Pin 5 terminated at the top body edge. ERC reported zero findings and the PCB comparison returned zero ECO rows. Regression tests cover two-digit number placement in all four directions and the generated U2 outline. [Power IO U2 in the schematic editor](../verification/schematic-pin-designators.png)

**2026-12-04 · W02-01 · Keep selection corners aligned after orientation changes.** Schematic drawing and selection hit testing use the same post-rotation snapshot. Verified in the Linux desktop with an unconnected R2, including a flip during drag followed by an in-place reverse turn. [Power IO verification](../verification/schematic-editing/README.md#selection-corners-after-rotation)

### Official LibrePCB catalog

2026-12-05 · W02/W06. The Linux desktop and CLI used the format-2 registry. All 39 libraries downloaded and their archives passed checksum checks. Across 1,837 device records, 808 completed native preview and saved successfully in separate fresh Power IO projects. Multiple physical pads sharing one logical signal blocked 859 devices. The other 170 reported variant, mapping, geometry or other reader limitations. Extending shared-signal mappings through placement and ECO is the largest remaining import gap. A device can represent several ordering codes.

In the desktop, searching for `l031f4` found STM32L031F4Px from the ST library. The preview displayed 20 bindings and a TSSOP footprint. Import, Place and Save All added U3 to the schematic. This placement was exercised on one device. The catalog-wide count covers import and save. [Desktop preview](../verification/library-import/official-catalog.png) · [Provider contract](library-import.md)

**2026-12-07 · W02/W06 · Shared-signal lands.** Repeated the preview and fresh Power IO project import/save sweep for the same 39-library registry snapshot. Of 1,837 devices, 1,625 previewed, imported and saved (88.5%). All 808 prior successes passed again. Of the 859 formerly blocked by shared signals, 817 now pass. The remaining 42 exposed missing device pad mappings (37), unconnected device pads (3), or signals with no device pad (2). Across the 212 outstanding devices the largest groups are ambiguous variants (53), unconnected device pads (44), missing device pad mappings (37), and multi-gate components (32). The sweep measures import and save; the following individual workflow also exercises placement and electrical behavior.

On a disposable Linux Power IO desktop, searched for C&K PTS645Sx70SMTR92, inspected the two-terminal switch and four-land footprint, selected terminal 1 and saw both mapped lands highlight. Placed S1, transferred it through the ECO, and saved the board. A separate offline regression wired the two schematic terminals to different nets, executed ECO and reopened the project. Pads 1/2 and 3/4 retained the correct nets. Renaming the first net through a second ECO kept all four PCB pad IDs. [Desktop preview](../verification/library-import/shared-switch-pads.jpg) · [Fixture and source](../../fixtures/libraries/README.md)

### SnapMagic downloaded part import

2026-12-05 · W02/W06. On an isolated Linux desktop, a ZIP made from a publicly posted SnapEDA 1N4148 export opened in Components. The user-visible preview showed the diode symbol, K and A pads and the retained STEP. Place added D3 to a Power IO copy. Validate and Execute transferred D3 to the PCB with square cathode and round anode. Save All, close, removal of the source ZIP, and reopening preserved the board. The initial ESP32-C3 trial stopped at hidden stacked power pin 3. That adapter also lacked bidirectional pins and custom mask/pad geometry. These are local package checks. [Diode source](https://github.com/Heinrich-XIAO/morseboard/tree/58b580c3198f1ea2c20bca4cec4f4f4fdbba17ad/PCB/1N4148) · [ESP32-C3 source](https://github.com/Caped-Crussader/VENDETTAFC/tree/35d83350ecc9c599caf4eed0946b28929292cea0/VFC/Library/ESP32-C3) · [Desktop evidence](../verification/library-import/snapmagic-diode.jpg)

2026-12-05 · W02/W06 follow-up. The same public ESP32-C3 export now imports. On a disposable Linux Power IO copy, the desktop previewed the ZIP, imported the symbol and footprint, and placed U3. Through the attached desktop session, one wire and label on VDD3P3 gave physical pads 2 and 3 the same net after ECO validation and execution. All 33 numbered PCB pads transferred. Gerbonara decoded 33 flashes each on top copper, mask and paste. Their positions and dimensions matched the source export at 0.001 mm resolution. The exposed pad measured 3.700 mm across in copper, 3.810 mm in mask and 2.350 mm in paste. A fresh project reopened in the desktop after removal of its input ZIP and showed the saved pin names, numbers and clock markers. Regression coverage exercises an unwired stack, malformed openings and a rotated bottom-side stencil. The outstanding [0.1.0 catalog search test](library-import.md#010-release-gate-and-planned-sources) covers finding a known manufacturer part number inside Copperfold under the accepted access model. [Package preview](../verification/library-import/esp32-c3-preview.jpg) · [Reopened schematic](../verification/library-import/esp32-c3-schematic.jpg)

**2026-12-05 · W01 · Launch and create a local project.** On Linux, launching the debug executable with no arguments displayed the Projects screen. New Project → Create made a fresh local project inside the selected Documents location and opened sheet1.edasch in the same window. The Projects panel showed zero schematic parts and zero board parts. [Startup contract](session.md)

**2026-12-05 · W01 · New project naming.** Creating a local project named demo from the Linux startup screen produced demo.edaproj, Sheet1.edasch and PCB1.edapcb. CLI creation and reopen also passed with a space in the project name. Names follow Altium's documented initial schematic and PCB names using Copperfold extensions. [Project and sheet creation](https://www.altium.com/documentation/altium-designer/tutorial/creating-project-schematic-document) · [New PCB document](https://my.altium.com/altium-designer/getting-started/adding-new-pcb-document-project)

**2026-12-05 · W02 · Delete a schematic selection.** On a Linux desktop Power IO copy, box selection around J1 and F1 followed by Delete reduced the component count from 17 to 15. One Ctrl+Z restored both components and brought the count back to 17. An engine regression also covers a mixed selection, invalid ID rejection, and restoration of pin bindings.

**2026-12-06 · W02 · Pin annotations.** Clock artwork is exercised on the ESP32-C3. The initial adapter lacked inversion bubbles and combined clock and inversion marks. The [symbol rendering specification](schematic-symbol-rendering.md) records the documented marks and proposed acceptance fixtures.

**2026-12-06 · W02/W06 · Imported logic symbols.** The Linux desktop reopened a sheet containing all seven downloaded models and the KiCad NOR reference after placement and ECO. All eight parts and 87 pads transferred. The AND and NOR bodies retained their distinct curved shapes and the NOR output pin showed a bubble at the body with the wire connected at the original hotspot. [Part-by-part observations](schematic-symbol-rendering.md#logic-package-checks-2026-12-06) · [Desktop](../verification/library-import/logic-gates.jpg)

**2026-12-06 · W02/W06 · DIP footprint silkscreen arc.** Imported the designer-downloaded 74HC02N ZIP in the Linux desktop and placed the rectangular symbol. The footprint retained the eight straight legend strokes and pin-1 notch. KiCad 10.0.6 independently upgraded the source arc to a semicircle curving toward the DIP body, with a 0.3048 mm radius and a 0.1524 mm stroke. ECO transferred pads 1–14. The saved project reopened with an empty ECO. Regression tests cover positive and negative sweeps in both footprint arc encodings. [KiCad footprint graphics](https://dev-docs.kicad.org/en/file-formats/sexpr-intro/#footprint-arc)

**2026-12-06 · W02/W06 · Place a split 74HC02.** The Linux desktop placed U1A and U1B with two clicks on Sheet1, ended placement, and resumed with U1E on Supply. An attached MCP client wired and transferred the package. PCB inspection found one 14-pad footprint with OUT_A on 1, OUT_B on 4, GND on 7 and VCC on 14. The generated purchase BOM listed one U1 and the placement CSV had one row. Source artwork determines whether a downloaded chip offers separate gates. [Desktop capture](../verification/library-import/multipart-74hc02.jpg) · [Reproduction and boundaries](multi-part-components.md#using-the-split-74hc02)

**2026-12-06 · W02/W06 · Package editing and library evidence.** Automated engine regressions cover release and reuse of occupied slots, independent gate transforms via group paste, cross-sheet transfer and grouped save, matching/locks, a reversible gate swap, DNP quantities, common/hidden pins, whole-chip occupancy and offline reopen. Native library editing guards mapped pins already in use. Substituted assembly parts and repeated sheet instances remain open. Public Altium documentation supplies the interaction reference. [Tests](../../crates/eda-engine/tests/multipart.rs) · [Reference and pin oracle](multi-part-components.md)


**2026-12-06 · W06 · PCB gate swapping and schematic back-annotation.** In a copy of the 74HC02 desktop project, an attached MCP client swapped U1A and U1B on the board. The project saved and reopened with a pending change. The desktop’s Design → Update Schematics review executed the swap. Inspection found the original schematic occurrence IDs at their original locations with units B and A, no pending change, OUT_B on physical pad 1 and OUT_A on 4. Pads 7 and 14 retained GND and VCC. The regression also verifies an attached track changes net, undo restores the pending request and an edited source blocks stale back-annotation. [Interaction reference](https://www.altium.com/documentation/altium-designer/sch-pcb/swapping-pins-pairs-parts) · [Regression](../../crates/eda-engine/tests/multipart.rs)

**2026-12-07 · W07 · Pick up a DIP by its body.** On a Linux desktop copy of the split 74HC02 project, a drag starting midway between the two pad rows previously left U1 at its staging position. After the fix the same point selected U1, and dragging from it with the selection cleared placed the footprint inside the board. Undo restored the staging position. A second drag from farther down the body also placed U1. A regression checks the DIP center, all four end pads and an exterior point at two zoom levels, all four rotations and both board sides. [Placement interaction](ui.md) · [Altium placement tutorial](https://www.altium.com/documentation/altium-designer/tutorial/component-placement-routing-board)

## EasyEDA manufacturer part search

**2026-12-07 · W02/W06 · Linux desktop.** On a fresh profile and blank disposable project, typed `esp32-c3`, selected the exact ESP32-C3 QFN listing (`C2838500`), inspected the 2D preview and imported it. Placed U1 through Components, validated and executed the Add Component ECO, saw U1 beside the board and saved all documents. Reopened a copy on a second fresh desktop profile in a network namespace with no external interface. U1 appeared on the sheet. The reopened owner's MCP documents contained 33 schematic bindings, 33 board pads and all 33 explicit top paste windows, including the exposed pad. The symbol retained its LCSC key and source notice. No downloaded vendor models are part of the fixture set.

**Coverage.** Live CLI preview also resolved RP2040 (`C2040`) with 57 pins and pads. The 0603 resistor `C25804` exposed a nonrectangular stencil cutout, which this importer rejects. Project-authored test records cover search ranking, mismatched identities, pin/pad validation, drill diameter, quarter-turn dimensions, aperture and source-notice round trips. Windows and macOS live acquisition, broader package coverage and provider terms for release remain open. [Library profile and sources](library-import.md#find-an-easyeda-part)

**2026-12-07 · W02 · Local KiCad file import.** In a disposable Linux desktop project, selected **Import from File**, opened the designer-downloaded 1N4148 ZIP under a different filename, previewed its diode symbol, two-pad footprint and STEP association, then imported, placed and saved D1. The package regression uses project-authored KiCad files and checks ZIP/folder equivalence. A saved-project regression verifies that reimporting an identical legacy `snapmagic` device through `kicad` creates no transaction and a changed pin still requires an explicit update. [File import](library-import.md#import-a-kicad-package-from-file)

## Logic Light from a blank sheet

**2026-12-07 · W01–W10 · Linux desktop.** Created a five-part board through the GUI, placed a file-imported inverter, wired five nets, validated the sheet, executed ten ECO rows and routed both copper layers. DRC reported zero violations. A fresh offline process reopened the native project with a clean DRC and an empty ECO. The five-entry BOM and independently decoded six Gerbers and seven plated hits agreed with the design. A second GUI run verified starter designators, linked footprints and two successive batches of staged packages. Searching EasyEDA by `SN74LVC1G14DBVR` and importing `C7835` transferred all five lands to the PCB, including its curved legend mark in the footprint model. This exercises a local Linux release build. Native installer and other-platform onboarding remain open. Starter passive artwork can still be difficult to distinguish at sheet-fit zoom. [Circuit, steps and screenshots](../verification/logic-light/README.md)

**2026-12-07 · Logic Light interaction audit.** All thirteen walkthrough steps were compared with Altium's public command and input documentation. A Linux replay confirmed the Design-menu ECO path and both PCB layer-switch shortcuts. It also reproduced the missing Place → Wire entry and the loss of an anchored wire stub on Esc. Track menu entry points, the clicked target, keyboard equivalents and command termination separately from electrical completion. [Per-step evidence and outstanding acceptance checks](../verification/logic-light/interactions.md)

**2026-12-07 · First-board interaction fixes (W01–W04, W06–W10).** On disposable Logic Light copies on Linux, both wire finish gestures preserved anchored geometry, pad pickup and Ctrl+click routing worked, and a manually routed two-via LED_A passed batch DRC. Removing the bottom leg triggered the unrouted rule when selected. The saved HTML net report, two BOM outputs, dirty close and reopen were also exercised. Subsequent milestones require separate acceptance evidence for the resulting design and the documented user interactions. [Per-step evidence and remaining gaps](../verification/logic-light/interactions.md#verification-after-the-fixes-2026-12-07)

## Fixed-resistor sourcing · 2026-12-08

| Workflow | Evidence | Remaining verification |
| --- | --- | --- |
| First search on a clean installation | The default resistor search covers two reference parts and parts already acquired in the project. | Open release gap. Search third-party parts by value from Components on a clean profile, including a value absent from the examples, with no catalog setup or developer credentials. [Acceptance](library-import.md#first-use-search-acceptance--2026-12-08) |
| Find and place orderable parts | On Linux, opened a blank schematic and searched Components for `20k`. Filtered the 0603 part to surface mount, 0603, 1% and 100 mW and the axial part to through-hole, 1% and 250 mW. Placed R1 and R2 with the same fixed-resistor symbol. | Windows and macOS desktop gestures. |
| Transfer to PCB and export | Validated and executed both Update PCB ECO rows. Enabled the BOM in the Output Job and generated files. R1 and R2 had distinct MPNs and order codes. The generated drill report counted two 0.800 mm plated holes spaced 10.160 mm apart. [Generated BOM](../verification/sourced-resistors/bill-of-materials.csv) | Physical assembly has not been tested. |
| Reopen offline and inspect CAD | Reopened the saved project in a fresh desktop process. The schematic and board each reported two parts. Exact lookup of `20.0KXBK-ND` showed the acquired axial model, bulk order code, pin mapping and drill. [Desktop capture](../verification/sourced-resistors/reopened-axial.png) | Automated native round-trip also checks solder lands, typed ratings and independent BOM rows for cut tape and reel. |
| Search DigiKey v4 | Tested the OAuth form, authenticated headers, filter discovery, paginated request and exact SKU lookup against a local HTTP fixture. A developer-owned sandbox app authenticated from the Linux wallet. The token endpoint returned HTTP 200. KeywordSearch and ProductDetails both returned HTTP 403. | DigiKey API Support confirmed the sandbox two-legged OAuth defect and correct app permissions on 2026-12-08. Fix date unknown. A separately credentialed production test returned 20 MPNs on the first page for each 20 kΩ ±1% query (0603, 100 mW and axial, 250 mW), and verified both example order codes. A clean Linux desktop profile also displayed the 20 live surface-mount results in Manufacturer Part Search. The public desktop sign-in, quota and data-sharing questions remain open. [Source contract](library-import.md#fixed-resistor-sourcing--2026-12-08) |

## Mouser desktop search · 2026-12-08

| Acceptance check | Linux desktop evidence on a routed Power IO copy | Remaining differences |
| --- | --- | --- |
| Configure a personal key and recover | A search with an empty isolated wallet showed where to configure the key. From the search window, opened **Configure API key…**, entered a test key, replaced it with the designer’s key and verified the isolated wallet entry. A fresh desktop showed **Search API key saved** in **Preferences → Parts Providers**. Cancel preserved the entry after selecting removal. Confirming removal deleted it. Inspected project and preferences files for credential leakage. | Individual key setup is Copperfold-specific. Windows passed a cross-target check. Native Windows and macOS credential dialogs remain unverified. |
| Search and place, design result | Selected a live exact-number match for the Yageo 20 kΩ reference. **Use matching local catalog part…** selected the existing local ordering record and 0603 footprint. Placed R2 on the schematic and clicked **Save All**. A fresh desktop reopened R2 and showed 18 schematic parts, up from 17. | Other live parts can be inspected. Placement through this handoff requires independently available catalog geometry and an exact manufacturer/MPN match. Live prices, stock and Mouser order codes from search stay out of the native design. |
| Search and place, interaction | From the schematic, clicked **Components → Manufacturer Part Search → Mouser**. Submitted a keyword with Enter, paged forward and back, selected **Exact part number**, submitted the MPN, clicked the matching row and inspected description, stock, price breaks and links. Clicked through to the local model and **Place on schematic**, clicked the sheet, and pressed Escape to finish. | Altium documents a Manufacturer Part Search panel with supplier choices and parametric filters. Copperfold uses a window and keyword or exact-number requests for Mouser. Panels-menu and context-menu entry, browser link activation and native Windows/macOS interactions remain unverified. |

[Altium workflow, consulted 2026-12-08](https://www.altium.com/documentation/altium-designer/components-libraries/searching-manufacturer-parts) · [Provider behavior and configuration](library-import.md#mouser-catalog-search--2026-12-08)

## DigiKey browser handoff · 2026-12-10

Altium exposes supplier information on the selected manufacturer part. Copperfold offers a browser search using the selected ordering identity. [Altium Manufacturer Part Search, checked 2026-12-10](https://www.altium.com/documentation/altium-designer/components-libraries/searching-manufacturer-parts)

| Acceptance check | Linux desktop observation |
| --- | --- |
| Design result | On a Power IO routed fixture copy, the browser handler received the selected DigiKey cut-tape code `311-20.0KHRCT-ND` and axial bulk code `20.0KXBK-ND`. Project documents remained byte-identical. |
| Interaction | Opened Components → Manufacturer Part Search, selected each offline row and clicked **Search DigiKey** in its details. The search window retained its selection. Used a capture handler to check the actual launch arguments. DigiKey page rendering, live Mouser-row clicks and native Windows/macOS activation remain unverified. |

## Part provider integration · 2026-12-10

| Acceptance check | Evidence and remaining work |
| --- | --- |
| IC and document result | On a routed Power IO copy, live public search returned STMicroelectronics STM32F103C8T6. Independent downloads produced a 114-page ST datasheet, a 14,315-byte symbol and an 11,195-byte footprint. Both CAD digests matched the rendering manifest. After Save All and a fresh process with unreachable HTTP proxies, the PCB filter counted 48 pads on U3 and ECO reported zero changes. |
| IC interaction | On Linux/X11, entered the MPN in Components, pressed Enter, selected the result, downloaded the PDF and inspected the CAD. Used the native save chooser for each asset, canceled a symbol save and retried it. Clicked Place on schematic, clicked the sheet, pressed Esc and used Design → Update PCB Document → Validate Changes → Execute Changes. The PCB displayed U3 outside the board. Windows/macOS gestures, additional document representations and choosing among footprint variants remain unverified. |
| Passive design and interaction | With a fresh Linux profile and blank project, searched for `20k`, selected surface mount, 0201, 5%, 50 mW and clicked Search. One of the first six catalog candidates matched. Placed Yageo RC0201JR-0720KL as R1, then searched for `22k` and placed RC0805FR-0722KL as R2. The shared session applied the ECO and enabled BOM output. After fresh reopen with unreachable HTTP proxies, the generated CSV contained both exact manufacturer part numbers and the 20 kΩ and 22 kΩ values. These records supplied CAD and MPNs. Supplier offers, broader parametric coverage and cross-source merging require separate evidence. |
| Recovery | Engine tests cover missing geometry, an incorrect digest, unsafe member names, mismatched record UUID, separate asset availability and preservation of attribution. An opt-in live test exercises the STM32 PDF and both model downloads. Multiple-document chooser behavior, CAD variants and visual geometry fidelity across the wider catalog remain open. [Interface and acceptance cases](part-providers.md) · [Public Altium interaction reference, checked 2026-12-10](https://www.altium.com/documentation/altium-designer/components-libraries/searching-manufacturer-parts) |

## KiCad footprint properties and pin-one marking · 2026-12-10

| Acceptance check | Evidence |
| --- | --- |
| Design result | Resolved the Datasheets.md STM32F103C8T6 ZIP on Linux. The symbol pins and LQFP lands both numbered 1–48. The native preview retained nine legend paths and the packaged STEP model. Imported into a routed Power IO copy and saved both library documents. The filled triangular mark becomes a closed outline with a preview notice. |
| Interaction | In the Linux desktop, opened Components → Import Library Part → Import from File, supplied the ZIP path and clicked Search. Inspected the symbol and top-view footprint, scrolled through the pin mapping and notices, clicked Import into project and Save All. This exercises the file path. Native chooser and Windows/macOS gestures were not retested. |
| Library corpus | A repeatable offline probe sampled the installed KiCad libraries and recorded failures per part. [Baseline, limitations and reproduction](../verification/library-import/kicad-corpus.md) |

## Imported schematic artwork · 2026-12-10

| Acceptance check | Evidence |
| --- | --- |
| Design result | A project-owned test imports hollow and filled circles, a filled triangle and a justified 90° label, saves the project and compares the entire reopened symbol. Circle extrema, outline width, label anchors and content are checked explicitly. See the [KiCad corpus comparison](../verification/library-import/kicad-corpus.md#after-the-symbol-geometry-changes--2026-12-10). |
| Interaction | Imported GD65232PW through the CLI into a Power IO fixture copy, reopened in the Linux desktop, searched Components, double-clicked the part, clicked the sheet, ended placement with Escape and used Save All. Zooming showed the inversion artwork and the RS232 and LOGIC body labels. Preview via the file chooser, rotated and mirrored placements, and Windows/macOS rendering remain unverified for this part. [Rendering contract and public reference](schematic-symbol-rendering.md#imported-symbol-drawings--2026-12-10) |

## Formatted symbol annotations and fills · 2026-12-10

| Acceptance check | Evidence |
| --- | --- |
| Design result | Imported a test symbol with a notched foreground polygon, a retraced contact stem and a justified, rotated bold/italic label containing subscript, superscript and overbar spans. Native save/reopen preserved the drawing. A geometry test checked triangulation in both windings and rejection of a crossing boundary. [Installed KiCad rerun](../verification/library-import/kicad-corpus.md#formatted-text-and-concave-fills--2026-12-10) |
| Interaction | On a Linux Power IO copy, imported a project-owned test package via CLI, reopened the desktop, searched Components, double-clicked CF-Art, clicked the sheet and ended placement with Escape. Zoomed and saved, then selected the part and pressed Space. The notch, raised/lowered glyphs and EN overbar followed the quarter-turn. File chooser, mirrored placement and native Windows/macOS rendering were not exercised in this check. [Placed artwork](../verification/library-import/symbol-artwork.png) · [Contract and references](schematic-symbol-rendering.md#imported-symbol-drawings--2026-12-10) |

### KiCad library import compatibility · 2026-12-10

| Acceptance check | Linux result | Remaining evidence |
| --- | --- | --- |
| Design result on a fixture copy | Imported and placed 74ALVC164245, wired its visible ground terminal, applied the ECO and reopened with all eight ground pads assigned. A separate CAM fixture produced independently parsed paste regions and a nonplated bore. | Per-device report covers preview/import/save for 374 devices. Placement, ERC and CAM were sampled separately. |
| Desktop interaction | Used the visible desktop-owned session through attached CLI/MCP clients. The existing file chooser and component placement entries did not change. | Mouse targets, keyboard completion, cancel and alternate menu paths were not independently exercised in this pass. |

References checked 2026-12-10. [Altium KiCad import](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import) · [Copperfold per-part evidence and remaining cases](../verification/library-import/kicad-corpus.md#connectivity-and-land-patterns--2026-12-10)

## First-board editing gestures · 2026-12-10

Tested in the Linux desktop on an isolated X11 display with a writable copy of routed Power IO. Each row records the design change and how it was made. [Public references and interaction contract](ui.md#pausing-a-first-board-gesture-for-properties) · [Earlier menu and keyboard acceptance](../verification/logic-light/interactions.md)

| Gesture | Design result | Observed interaction |
| --- | --- | --- |
| Place a component | A second resistor appeared horizontally with the edited 22k value. Undo removed it. | Selected 1k in Components, clicked Place, rotated with Space, pressed Tab, edited Value, clicked canvas Resume and placed on the sheet. Esc ended repeated placement. |
| Draw a wire | A stub committed with the vertical leg first. Undo removed the whole wire. A separate straight stub committed from the Active Bar and was also undoable. | Started with sequential P, W, clicked an anchor and pressed Tab. Selected Vertical first, clicked empty canvas and pressed Backspace while paused. Esc resumed. Enter anchored the end, Esc finished the wire and a second Esc left Wire. Tested the Active Bar exit on the straight stub. |
| Move a footprint | J1 followed the new pickup position and rotated by one quarter-turn as one undoable edit. After undo, the original pad alignment and connections returned. | Grabbed J1 by a pad, dragged, pressed Tab and released while paused. Switched off connected tracks, rotated, resumed with Esc and clicked to place. A second run used Shift+F1 → Edit move properties and canvas Resume. The status bar reported “Placed J1”. |
| Route copper | A new top-layer GND track committed in one edit. Dropping a subsequent unfinished connection left the first track in place. Undo restored zero DRC findings and an empty ECO. | Ctrl+W, click J1 pad and an anchor, Tab, change conflict mode, Esc to resume, Backspace, click a new bend, Enter to commit. Esc twice on a subsequent pending connection dropped the preview and exited Interactive Routing. |

A desktop regression also sends pointer clicks, Space, Backspace and Enter during paused wire and route previews, checks the stored drawing coordinate and pending vertices, and exercises both stages of Esc. The Linux runs sampled the entries above. Other entry points, native Windows/macOS gesture delivery and comparison in a live Altium session were not exercised in this pass.

## Packaged preview · 2026-12-10

| Acceptance check | Evidence |
| --- | --- |
| Saved design | The extracted Linux 0.1.0 candidate opened its acquired STM32 offline. U1 retained 48 pads and the design had zero ECO rows. Both packaged demo projects passed ERC, DRC, save and reopen. |
| Desktop interaction | A fresh Linux profile launched without arguments, created a blank project through New Project, searched via Components and Enter, saved the PDF with the native chooser, inspected and placed the CAD, then validated and executed Update PCB and used Save All. Windows and macOS package gestures remain unverified. [Candidate procedure](../verification/0.1.0-rc1.md) · [Altium Manufacturer Part Search](https://www.altium.com/documentation/altium-designer/components-libraries/searching-manufacturer-parts) |

### Windows desktop startup · 2026-12-11

| Check | Evidence |
| --- | --- |
| Persist a PCB edit | On the Windows laptop the maintainer made a small PCB edit in RC1, saved, reopened the project and observed the edit intact. |
| Open the application | The Windows laptop run of RC1 opened a console alongside Projects. Closing that console killed the application. The RC2 executable declares the Windows GUI subsystem. Desktop launch, including opening a project by filename, leaves the console unattached. Both example scripts start the GUI and return immediately. On the same Windows laptop the maintainer confirmed RC2 opened the GUI on its own and reopened the previously modified project. |
| Preserve other entry points | The executable still accepts CLI and stdio MCP commands through inherited handles. Command modes can attach to an existing parent console. The Windows desktop smoke test now checks that the live visible owner has no attached console, then exercises IPC, DRC and saving. Packaging rejects a console-subsystem executable. Native CI verification of this revision is pending. [Windows standard handles](https://learn.microsoft.com/en-us/windows/console/getstdhandle) · [AttachConsole](https://learn.microsoft.com/en-us/windows/console/attachconsole) |

### Windows public-download launch · 2026-12-12

The maintainer downloaded and extracted the public 0.1.0 Windows ZIP on the same laptop used for RC2. Smart App Control blocked the released executable before Projects opened. Inspection of both executables confirmed the GUI subsystem and an empty embedded certificate table. RC2 was a MinGW cross-build transferred by SCP. The public release was a distinct MSVC build downloaded in a browser. The signing state is known, but the individual reputation verdict and the reason RC2 was allowed were not observed.

**Signing deferred.** The maintainer chose to continue distributing unsigned Windows builds for now. When a signing identity becomes available, sign the executable before packaging. On a Windows machine with Smart App Control enabled, download the published ZIP in a browser, extract it, launch the executable from Explorer and reopen the test project. Record the executable digest, verified publisher and launch outcome. [Microsoft Smart App Control FAQ](https://support.microsoft.com/en-us/windows/security/threat-malware-protection/smart-app-control-frequently-asked-questions)

### KiCad project inspection and placed parts · 2026-12-13

| Acceptance check | Evidence on Linux | Open work |
| --- | --- | --- |
| Design result | Read a private KiCad 9 project copy with five logical sheets and nine occurrences. All 208 on-board schematic parts resolved by UUID path and all 702 assigned component pin/net pairs matched KiCad's exported netlist. Imported 202 saved placed-part definitions through the native library command, saved together and confirmed their identities after reopening. Five additional board-only footprints were inventoried. The project-owned regression exercises two occurrences, independent references, board-local land sizes, pin numbering and rotation. | Six placed definitions blocked by custom copper, plated slots, user-layer artwork or filled zero-width legend geometry. Repeated editable sheets, schematic wiring, board geometry, rules, ECO and manufacturing equivalence remain open. |
| Interaction | In an isolated Linux desktop project, selected Components → Import Library Part → Import from File, entered a project path, searched by reference using Enter, inspected the two-pin mapping, clicked Import into project and Save All. | The native file picker and other platforms are unverified. Whole-project File → Import Wizard is a documented target. [Public import workflow and acceptance gates](kicad-project-import.md) |

### KiCad placed part recovery · 2026-12-13

| Acceptance check | Linux result | Open work |
| --- | --- | --- |
| Design result | All 208 placed definitions from the private KiCad 9 fixture passed acquisition and native library reopen. Placed the six previously blocked parts on a separate unwired inspection board via MCP. Compared the complete six footprint records with previews after ECO, save and reopen. Empty subsequent ECO. Verified five plated slots, pad-owned clipped copper with separate mask and paste, three unassigned copper regions and one filled silk mark. The synthetic regression checks rotation, invalid geometry and output blocking. | Routing, full DRC and fabrication for these features, plus editable whole-project conversion. |
| Interaction | Opened the six-part copy on an isolated Linux desktop and double-clicked the PCB in Projects to inspect the rendered shapes. Acquisition uses the existing Import from File path. | New geometry preview clicks, alternate entry points, Windows and macOS unverified. [Reference and supported geometry](kicad-project-import.md#placed-footprint-geometry--2026-12-13) |

### KiCad schematic conversion and channel annotation · 2026-12-13

Public references reviewed on this date. [Altium KiCad Import Wizard](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import), [channel annotation](https://www.altium.com/documentation/altium-designer/schematic/creating-multi-channel-design) and [automatic net naming](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity).

| Check | Linux evidence |
| --- | --- |
| Design result | Converted a byte-identical private KiCad project copy. Five documents, nine occurrences, 116 editable component symbols and 208 physical references. Compared sorted reference/pin groups against an independently exported KiCad XML netlist. All 228 groups matched, including 68 singleton groups. After the 368-row ECO and native reopen, all 208 references and all 160 multi-pin pad groups matched, with zero pending changes. ERC reported four interface findings for two USB signals with different parent and child directions. The [two-instance regression](../../crates/eda-engine/tests/kicad_project.rs) deliberately supplies conflicting board connectivity, checks the comparison warning, physical references, global supply, automatic naming and wired no-connect errors. |
| Interaction | From the Linux X11 start screen opened File → Import Wizard, typed a project path, used Next, inspected the proposed files and notices, went Back, advanced again and clicked Finish. Double-clicked the shared zone document in Projects, selected Zone4 and returned to Editor. Design → Update PCB Document → Validate Changes → Execute Changes showed 368 done and zero skipped. Closed the ECO and used Save All. Verified the resulting files through a fresh session. |
| Differences and unverified paths | The wizard offers one KiCad schematic path and creates a blank PCB. No PCB geometry conversion. Components stage outside the board in a long row. Browse dialogs, explicit Cancel, launching from an already open project, removing an imported pin mark, the final comparison counter and Windows/macOS gestures remain unverified in the UI. No alternate shortcut or context menu established. [Scope and omissions](kicad-project-import.md) |

## Polygon pours and CAM · 2026-12-13

Linux x86-64, software rendering on isolated X11. [Altium public signal-layer polygons](https://www.altium.com/documentation/altium-designer/pcb/signal-layer-polygons) reviewed 2026-12-13. [Contract and departures](polygon-pours.md). No licensed comparison.

| Task | Design-result acceptance | Interaction acceptance |
| --- | --- | --- |
| Place and edit | On a routed Power IO copy, a top GND pour followed the perimeter. Dragging the upper-left vertex withdrew copper. Undo restored the corner. Saved at revision 1. A bottom cutout on a private test copy visibly excluded copper. Engine tests cover reopen, priority, relief, keepouts, islands and invalid outlines. | Exercised Place → Polygon Pour, Use Board Outline, right-click inside → Polygon Actions → Properties, Edit Vertices, drag, right-click finish, Ctrl+Z, Ctrl+S and Repour Selected. Cutout used Start Placement, clicks, Backspace and right-click. Enter, Escape, first-corner finish and keepout placement unverified in the GUI. |
| Manage and repour | Shelving bottom GND on a private test copy exposed 73 GND groups. Undo restored the plane. Dragging C9 on a fresh copy changed both copper Gerbers. Ctrl+Z restored both byte for byte. | Exercised Tools → Polygon Pours → Polygon Manager, bottom row, Shelved, Apply, visible fill disappearance, component drag and undo. Restore All, Repour All, direct property edits to spoke count and layer priority, and MCP entry unverified interactively. |
| Transfer and plot | Private regression copy, 208 parts, 1,182 tracks, 194 vias. Transferred two GND pours and one bottom exclusion. Added one 0.2 mm nominal top GND link between J11 B1 and pad 25 separately. Reopen gave zero ECO rows and zero current DRC findings. Gerbonara parsed six Gerbers, 284 plated operations including five slots and five nonplated holes. Independent copper check passed 833 assigned terminals on 160 nets. The same verifier rejected the unbridged board for split GND. | CLI transfer and export, desktop project-tree PCB open and visible layer inspection verified. No desktop zone transfer wizard. GUI output generation for this board and Windows/macOS remain unverified. U2 module legend extends about 5.16 mm beyond the bottom edge. Review the antenna overhang, silk, mask, assembly and source rule coverage before fabrication. |

## Silkscreen export · 2026-12-13

[Altium Silkscreen Preparation](https://www.altium.com/documentation/altium-designer/preparing-silkscreen-pcb) reviewed 2026-12-13. [Copperfold output behavior](outputs.md#silkscreen-at-the-board-edge).

- **Design result, Linux.** Re-exported the saved private regression preview into a separate directory. Gerbonara measured the minimum top overlay Y changing from −5.1635 mm to 0 mm. U2's two side strokes end at the perimeter and the exterior crossbar disappears. Copper, masks, outline and drills matched the previous plots byte for byte. The independent copper check passed 833 assigned terminals on 160 nets. Tests cover stroke width, dots, fills, notches and diagonal edges.
- **Interaction.** Verified the shared export path via CLI. The automatic operation needs no editor action. The full module outline remains part of the PCB. Altium's Tools command, rule-based preparation and interactive movement remain deferred. Desktop Output Job invocation for this change, a bottom-side physical sample and other platforms remain unverified.

## Fabrication masks and stencil · 2026-12-13

[Altium pads and vias](https://www.altium.com/documentation/altium-designer/pcb/pads-vias) reviewed 2026-12-13. [Transfer scope](kicad-project-import.md#transfer-solder-mask-settings--2026-12-13) and [output rules](outputs.md#via-tenting-and-mounting-holes--2026-12-13).

- **Design result, Linux x86-64.** On a private regression through-via copy, imported tenting on both sides of 192 vias and opened both masks over four mounting holes. Compared the plotted masks and paste against the registered Rev A archive with Gerbonara and Shapely. Each lies within the other's 2 µm envelope. Three reduced stencil windows agree within 1 µm per edge. Reopened after synchronizing the USB child port directions to the parent. ERC, DRC and ECO were empty. Independent copper and drill parsing connected 831 assigned terminals across 160 nets without detected shorts. J11 routing, pour geometry and legend artwork differ from Rev A. This measures the exported board against its assigned nets and does not certify fabrication.
- **Interaction, Linux software-rendered X11.** On a separate desktop copy, opened PCB1, chose Design → Mounting Holes…, clicked the 262.5 × 127.5 mm row, cleared Top and clicked Apply Changes. The view focused on the hole. Export via the attached CLI lost only that top flash. Ctrl+Z restored all nine Gerbers and both drill programs byte for byte. Import is CLI-only. Context menu, alternate keys, other platforms and comparison with a running Altium session remain unverified.
- **Regression checks.** Power IO checks read archived legends with their original coordinates and compare new edge-clipped marks by bounds and area. The two-sided export fixture exercises a top-only hole aperture. Variant archives retain their pre-clipping legend. Fresh releases are independently checked against the native board.

## Routed KiCad wizard and PCB zoom · 2026-12-13

[Altium import](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import) and [PCB shortcuts](https://www.altium.com/documentation/altium-designer/shortcut-keys/pcb-editors), reviewed 2026-12-13. Linux X11 software rendering. [Scope](kicad-project-import.md#routed-board-import--2026-12-13)

- **Import result.** Private regression copies matched 160 connected groups and recovered 208 placements, 1,181 segments, 194 vias, three polygons and four mounting holes. DRC and independently parsed copper detected an open on the unmodified import. Accepted a proposed 0.25 mm J11 link on the desktop copy. The exported board passed DRC and independent Gerbonara connectivity across 833 terminals on 160 nets. All 284 plated and five unplated drill operations matched Rev A within 1 µm. Both masks and pastes agreed within 2 µm. Copper reliefs and silk differ. The original USB direction mismatches remain flagged. Regression covers repeated placements on either side, reopen and rejection of unmapped copper.
- **Import interaction.** Exercised File → Import Wizard, source path entry, Next, notices, disabled Finish until acknowledging three microvias, optional link, Finish and opening PCB1 in the saved project. Repeated after introducing background preview. Alternate entries, browse and cancellation during processing unverified.
- **Zoom result and interaction.** On the imported PCB, exercised Shift+PgUp, Shift+PgDn and Ctrl+PgDn at the canvas. Shift uses reversible 1.05× steps around the cursor. Plain PgUp/PgDn use 1.5× and remain unverified by keyboard. Exact Altium step factors unverified. No model mutation.

## Integrated simulation replay · 2026-12-24

SIM-001–005 · [ordered checks and public filter tutorial](../verification/012-s01-audit.md#acceptance-scripts) · [reproduction](../verification/012-replay.md) · [results](../verification/012-s12.md#architect-replay) · [Packaged replay](../verification/0.12.0-readiness.md#extracted-linux-package)

- **Design.** Generate, reopen and inspect the powered filter and two-channel relay. Check mapping, bias, transients, AC, corner after revision, occurrence isolation, retained data, undo and Power IO limits against independent controls. Treat the agent divider and relay as local scenarios.
- **Interaction.** On X11 and native Wayland follow creation, first save, Panels access with a long status, component placement, verification, setup, separate runs, F9, legend cursors, save and reopen. Check the failed relay model and repair. See the step record for prepared transitions and alternate entries still unverified. DC-410 tracks focus when adding a sheet to another project.

## Agent-assisted experiments · 2026-12-24

SIM-001–005 · DC-389–391 · [A1–6 and public references](012-s11.md) · [acceptance](../verification/012-s11.md#acceptance)

- **Design.** Compare compiled pins with intended groups, distinguish a local label-only path from an electrical fault, undo the additions and verify prior geometry. Change the divider, reject obsolete results, redo, save and reopen. Check the 5 V supply sweep, AC bypass and forward diode against independent calculations.
- **Interaction.** Use the local [MCP sequence](mcp.md) for inspect, edit, verify, experiment and measure. Review proposed evidence and mapping on X11 and native Wayland. Exercise cancellation, explicit approval, stale input and reopen. The agent handoff is Copperfold-specific. Extended ERC and highlighting remain DC-409/108. No automatic extraction from a PDF or sign-off of a fitted device.

## Variation and saved simulation data · 2026-12-24

[H1–8 and public references](012-s10.md) · [review and acceptance](../verification/012-s10.md#acceptance) · SIM-003/004/005

- **Design check.** Six Cartesian divider points in both directions, negative DC tolerance and fixed 1 kΩ, ten Gaussian draws and deterministic CLI/MCP comparisons. Tested both filter corners, the 20 µs transient period, 10/12/14 V relay sweeps and 240/120 Ω load exports against calculated values. Interrupted pass 3 of 4 and restored the incomplete document offline.
- **Interaction check.** X11 and native Wayland. Run from headers and F9, Abort during simulation, Lock, Save As, double-click generated data, compare rerun, right-click waveform for A/B and drag, Copy/Paste across charts and File → Export → Chart → All. See linked evidence for corrections and unexercised routes. Remaining advanced studies DC-148, digital DC-149 and chart work DC-404–408 in M20.

## Analysis and measurements · 2026-12-24

[A1–7, amendments and reference links](012-s09.md) · [review and acceptance](../verification/012-s09.md#acceptance) · SIM-003/004/005

- **Design check.** CLI and MCP matched on native active filter, combined RC and two-axis DC. Compared complex gain and phase against independent equations, RMS and pulse timings against waveform definitions, integrated current against capacitor charge, passive overrides and zero bias against the divider. See replay for invalid settings and solver tests.
- **Interaction check.** X11 and native Wayland. F9 on the wired filter, switched between transient and AC, right-click legend, Wave menu, drag both cursors across calculated corner, verify signed difference, return to chart and Cursor Off. See linked acceptance for measurement editing, Settings, persistence and limitations. Remaining DC-134 saved documents in S10, DC-135 specialist analyses and DC-399–402 in M20.

## Schematic measurements · 2026-12-24

[P1–4 and public references](012-s08.md) · [review and replay](../verification/012-s08.md#acceptance) · SIM-003/004

- **Design check.** Power IO resistive control, 4 V applied. R1.2 absorbs 4 mW and R1.1 returns 1 mW, device total 3 mW. Correct signs on both differences. CLI and MCP matched. Verified instantaneous power on 11,017 transient samples. Separate saved setup offsets and visibility matched after restart.
- **Interaction check.** X11 and native Wayland on separate copies. Active Bar all four types, Simulate submenu, Dashboard Add, Tab and Resume, repeated placement, cancel incomplete pair, retry wrong node, F9, retarget, undo/redo, Plot and waveform cross-probe. See linked replay for route limits and overlay retests. Placed probes on compiled IO and Zone1, each independently read 12.5 mW. Pending solves across both platforms, high DPI and small window unverified. DC-398 tracks compact preview scales and interactive acquisition.

## Simulation sources · 2026-12-24

[D1–5 and public references](012-s07.md) · [independent reviews and replay](../verification/012-s07.md#acceptance) · SIM-003/004

- **Design check.** Two saved setups after a shared pulse edit and detachment returned 6/6 then 3/6 V peaks through CLI on each desktop's files. MCP accepted consistent snapshots and refused inconsistent links. Checked AC phase, polarity, E/G/H/F, digital word order, interpolation, analytic transient samples, invalid refresh and Undo ownership.
- **Interaction check.** X11 and native Wayland. Dashboard Add, Simulate direct and tutorial sequence, toolbar, Tab, repeat, right-click, cancellation, CSV, Undo, shared edit, detachment, narrow panel and reopen. Copperfold attaches two terminals to existing nodes. Detached panels temporarily hide to expose the sheet. DC-255 chooser workaround. Event semantics remain DC-149, presentation and specialty controls DC-395/396. No-excitation dispatch DC-397.

## Simulation scope and verification · 2026-12-24

[A1–A4 and public sources](012-s06.md) · [review and checks](../verification/012-s06.md#acceptance) · SIM-001/002/003

- **Design check.** Power IO with a repeated IO child measured −5 mA combined and −2.5 mA per occurrence, population variant or masked parent branch. CLI and MCP on saved copies. Compared BOM, variant BOM, PCB, ECO and unmasked ERC. A split net cannot silently inherit the former reference.
- **Interaction check.** X11 and native Wayland. Panels, Affect, compiled tabs, variant routes, Start Verification, stale, Update, F9, Messages and narrow views. All three Compile Mask entries, Enter and pointer placement, Tab, resize, collapse and persistence. The Dashboard uses Copperfold tabs and a run footer. Move the floating panel if it covers Messages. Untested alternatives in the review.

## Model placement and creation · 2026-12-24

[G1–G5 and public sources](012-s05.md) · [review and checks](../verification/012-s05.md#acceptance) · SIM-001/002/003

- **Design check.** A generated 3-pin divider, wired and saved from both desktops, measured 1.25 V at 5 V in CLI and MCP. Physical and virtual diode pin order distinguished. Unresolved virtual loads blocked physical release. Checked 536 transformed wire contacts in engine. Held-out forward diode points, switch hysteresis and powered amplifier controls passed. Fit revision retained prior data.
- **Interaction check.** Linux X11 and native Wayland. Components and Simulate routes, right-click Place, Tab, repeat, rotate and cancel. Acquired provider model and persisted preference. XSpice Model Wizard with CSV, graph, Restore, manual adjustments, preview, export, staging and discard, Save All and offline revision. Narrow checks via reviewer. DC-255 file chooser workaround still applies. Local provider fixture only. Other model families remain DC-392–394. Full filter replay in S12.

## Simulation assignment management · 2026-12-24

[Contract U1–U5 and public references](012-s04.md) · [desktop and numerical checks](../verification/012-s04.md#acceptance) · SIM-001/002/003

- **Design check.** Split U1, independent loads, shared return, explicit wrapper. Mixed scopes refused. A hidden B override survived reopening with 0.833333 V on B. Revising one cached consumer left the other at 2.5 V. Same-reference replacement invalidated mapping and probe. Repairing one setup left the second stale. Physical BOM and ECO unchanged.
- **Interaction check.** Linux X11 and native Wayland. Properties and Dashboard Edit Model, Part navigation, mapping and symbol preview, View Parameters, Tab, Space, Escape, exclusion and re-review, F9, library child revision and separate setup save. Inline review replaces a modal. Unplaced parts disabled. DC-255 still affects X11 chooser visibility. Repeated sheets exercised in engine only.

## Vendor model compatibility · 2026-12-24

[Contract V1–V4 and dated sources](012-s03.md) · [review, controls and limits](../verification/012-s03.md) · SIM-001/002

- **Design check.** Power IO D2, parent and two inherited variants at 10, 100 and 1000 µA. Nine solver points agreed with independent flat equivalents and theory within 2 µV. A Windows-1252 source with CRLF survived ZIP import, native library reload, setup relocation, CLI and MCP replay and manual export with identical digest. Forged metadata and invalid dependencies rejected.
- **Interaction check.** On X11 and native Wayland exercise Simulate → Simulation Dashboard → Verification, Model Path, Properties → Edit Model, Load SPICE file…, change before confirm, Retry, Cancel, corrected map, F9 and Components → Import from File. [REF-42/44](../verification/visual-references.md) use a two-column editor. Copperfold shows prior mapping, source and diagnostic inline. X11 chooser overlap remains DC-255. Full graphical KiCad project import, Windows and macOS remain unverified.

## Simulation model discovery · 2026-12-24

[Contract D1–D4 and dated public references](012-s02.md) · [review and reproduction](../verification/012-s02.md) · SIM-001/002 · Power IO copies on X11 and native KWin Wayland, 1920×1080 at 1×.

- **Design check.** Assign a local J3 divider and repeat with an installed override. At 5 V, F9 gave 1.25 and 1.666667 V respectively. Save setup, relocate and reopen without the library. CLI and MCP also reproduced the local result. Missing review blocked dispatch. Stale file and deleted sibling checks passed after correction. Offline 20k distinguished acquired model evidence from unknown data.
- **Interaction check.** Simulate and Panels routes, Properties Edit Model, source tree, Apply, Cancel, refresh, error recovery, Messages, F9, Project setups, Has Simulation and unpinned Components → header context → Select Columns passed in the exercised paths. Model editor inline, narrow filter and Details stacked. X11 chooser could be partly obscured (DC-255). Installed-path picker variants and mid-scan project changes unverified. Source ranking is local. S4 owns library updates, S5 placement preference, S6 full scope.

## Simulation retrospective · 2026-12-23

SIM-001 through SIM-005 · [S1 inventory and ordered checks](../verification/012-s01-audit.md) · [review](../verification/012-s01.md). Compare results against independent calculations, including edits and rejected inputs. Separately replay the documented placement, dashboard, plot and recovery interactions on both Linux backends. These are planned checks for [S2–S12](../plans/0.12.0.md). Prior evidence below retains its original limits.

## Simulation Dashboard · 2026-12-13

Linux x86-64, isolated X11 desktop, Fedora ngspice 47. [Altium verification and preparation](https://www.altium.com/documentation/altium-designer/circuit-simulation/verifying-preparing-project) and [run commands](https://www.altium.com/documentation/altium-designer/circuit-simulation/configuring-running) reviewed 2026-12-13. [Implementation and limitations](simulation.md)

| Task | Design result | Interaction |
| --- | --- | --- |
| Scope and model | A desktop test exposed use of the active drawing alone. Corrected to compile the complete hierarchy. On a private copy the R81/R82 divider now agrees across the GUI, CLI and MCP at 0.802568 V for 5 V excitation. Power IO tests use schematic nets even with the PCB nets removed. | Exercised Simulate → Simulation Dashboard, Verify and Run Simulation. Verified F9 opens the project setup, the part list shows pin mappings, and Project setups switches models. Panel alternatives, manual file picker, save dialog and direct schematic probe gestures unverified. |
| Stimuli and analysis | Live tests checked an RC circuit at DC, at one time constant and at cutoff. The Power IO 1 mA current source gave 0.846733 V and −32.1419° at 1 kHz. Missing DC paths are rejected. | Switched to Sources & probes, toggled an extra probe and ran with F9. On the private regression copy, switched between saved step, AC and DC setups and selected source current. |
| Results | Reset R1/C1 reached 2.07672 V at 0.99738 ms with a finite 3.3 V rising edge. Phase at 158.49 Hz was −44.88°. | Clicked the waveform, switched phase and entered a synthetic reading of 2.1 V against 2.064426 V. Difference displayed as +0.035574 V. No physical measurements available. |
| Model fitting | Read two approximate points on the 20 °C forward curve of [Lite-On MOC302x, Fig. 4](https://www.es.co.th/Schemetic/PDF/MOC3023S-TA1.PDF). At 1 mA and 10 mA used 1.085 V and 1.210 V. MCP reported IS ≈ 2.09 pA and N ≈ 2.10. With an ideal 3.3 V drive and 330 Ω, K6 input current magnitude is estimated at 6.41 mA. | Inspected the saved source and mapping on the desktop, then read I(V1) after running. Automated tests reject unreviewed fits. No model for the full optocoupler or physical validation. |

## Page-key zoom correction · 2026-12-14

[Altium schematic shortcuts](https://www.altium.com/documentation/altium-designer/shortcut-keys/schematic-editors) and [PCB shortcuts](https://www.altium.com/documentation/altium-designer/shortcut-keys/pcb-editors) reviewed 2026-12-14. Both document cursor-relative Page Up and Page Down. Copperfold extends PCB fine zoom to schematic sheets for consistency. The 1.5× and 1.05× factors are Copperfold choices.

- **Design result.** Linux, disposable routed Power IO. Both editor views returned to the same bounds after each reciprocal zoom pair. The regression test checks camera scale, quick Shift release, two presses in one frame and Ctrl+PgDn fit.
- **Interaction.** In isolated X11, exercised PgUp, PgDn, Shift+PgUp and Shift+PgDn over both canvases after Ctrl+PgDn. The old handler skipped schematic tabs entirely and could lose Shift on a quick press. The corrected handler reads modifiers on each key event and leaves focused text fields and modal dialogs alone. View menu labels advertise the keys. Alternate menu invocation, child tabs and other platforms unverified.

### Imported schematic paper · 2026-12-14 · Linux

| Check | Evidence |
|---|---|
| Design result | A temporary private regression copy with the shared channel changed to US Legal portrait converted via CLI with 5 documents, 9 occurrences and all 160 connectivity groups matching. Checked the saved channel dimensions and A4 dimensions on the other four files. Native reopen succeeded. The KiCad integration test asserts A3 portrait and custom child dimensions both before and after native reload. |
| Interaction | [Altium Page Options](https://www.altium.com/documentation/altium-designer/schematic) reviewed 2026-12-14. Properties → Document Options → Page Options uses the same size list as conversion. Import Wizard, border double-click, preset selection and undo were not exercised in this check. Printing remains open. |

### Schematic simulation probes and offline package · 2026-12-14

Public references reviewed 2026-12-14 include [Altium probe targets and current direction](https://www.altium.com/documentation/altium-designer/circuit-simulation/verifying-preparing-project) and [operating point display](https://www.altium.com/documentation/altium-designer/circuit-simulation/configuring-running). Linux x86-64, ngspice 47. See [simulation](simulation.md) for limitations.

| Check | Evidence |
|---|---|
| Design result | On a routed Power IO copy, the egui test placed a current probe at R1 and a voltage anchor on +5V without changing the design revision. Reloaded the experiment and prepared the deck. Real solver tests measured both current directions, DC pin power, transient and AC. With temporary private regression setups, R81 pin 2 read −80.257 µA and −64.412 µW at 0.802568 V. Reset measured 2.07672 V at 0.99738 ms. No bench measurements. |
| Interaction | Injected pointer clicks in the editor on Linux. Verified pin and wire targets, opening Results from a tag using a synthetic AC plot, and returning to the wire via the location request. The test initiated the tools directly. Menu traversal, Dashboard Add, F9, Show on schematic button click, cancellation, DC tag appearance and repeated channel navigation remain unverified in a live window. No Active Bar or context-menu probe entry. |
| Package | Built the private solver and packaged a stripped debug Copperfold executable on Linux. Extracted the archive, cleared PATH and removed the solver override. Power IO ran at 0.84673 V at 1 kHz. Both examples passed ERC, DRC, save and ECO checks. Windows and macOS builds and native desktop startup with the packaged runtime remain unverified. |

### Simulation model acquisition and verification · Linux · 2026-12-14

[Altium simulation preparation](https://www.altium.com/documentation/altium-designer/circuit-simulation/verifying-preparing-project), reviewed 2026-12-14. [Supported scope](simulation.md#acquire-and-verify-spice-models)

| Check | Evidence and remaining gaps |
|---|---|
| Design result | KiCad ZIP/folder test recovered the linked diode source and pin hints after native save/reopen and removal of the source package. Unsupported include produced a notice. Embedded divider setup round-tripped. On a routed Power IO copy, desktop and CLI ngspice gave 1.25 V on IO_IN and −1.25 mA entering J3-2. Solver tests cover reordered terminals, DC match and mismatch, diode fits, NPN and NMOS drain or collector current, AC and transient response. |
| Interaction | Isolated X11 desktop with software graphics and adjacent setup. F9 opened Results with PASS and schematic readings. Clicked Models, scrolled to J3, confirmed mapping 1/3/2, cleared review and pressed F9. Run was blocked with the model and review instruction. Restored review and F9 returned PASS. Properties entry, menu and context alternatives, native file pickers, editing mappings and creating comparison rows by mouse remain unverified. No live Altium comparison. |

### Component authoring · 0.3.0 development

Linux, isolated X11 desktop, routed Power IO copy, 2026-12-14. [Public Altium sources, controls and scope](component-authoring.md#reference-and-deliberate-scope). No licensed comparison. Untested alternate entries and other platforms remain unverified.

| Workflow | Design result | Interaction and recovery |
| --- | --- | --- |
| Symbol and footprint | Placed an authored two-pin U3 and observed two through-hole pads off-board after the ECO. Reopened the same schematic. Tests check retained bindings, pad IDs, overlapping pad refusal and native round trip. | File → New → Component, changed name, dragged a pad, Save to Project, Components double-click, placement click, Escape, Project → Update PCB Document, Validate Changes, Execute Changes and Save All. Components → New Component, freehand drawing controls and surface pad entry unverified in desktop. |
| Mechanical | Reopened the saved body at its original dimensions. Box and cylinder mesh tests verify opposite directed edge pairs, positive signed volume and STL facet counts. | Clicked Place 3D Body and dragged to rotate. Cylinder toggle and native export chooser unverified. |
| Simulation and mapping | Numeric resistor source and P/N mapping reopened. Tests verify nonsequential suggestions, invalid assignments, rejected control blocks and warnings for changed mapping hints. | Started with the resistor example and checked Pin Mapping. A third pin flagged a missing pad. Place Pad cleared the mismatch. Live solver use of that specific component remains unverified. |
| Editing and reuse | Changing a placed footprint was refused. Saving an independent three-pin copy left the original placed part intact. Tests verify undo, stale edit refusal and independent portable identities. | Right-click → Edit Component, dragged pad, attempted save, used Undo and Save as Copy, placed pin and pad, right-clicked to finish, Ctrl+S then Save All. File chooser round trip and window close guard unverified interactively. |

### Generic devices and repeated drivers · Linux · 2026-12-14

[Altium simulation preparation](https://www.altium.com/documentation/altium-designer/circuit-simulation/verifying-preparing-project) and [analysis setup](https://www.altium.com/documentation/altium-designer/circuit-simulation/configuring-running), reviewed 2026-12-14.

| Check | Evidence and remaining gaps |
|---|---|
| Design result | On a private test copy, drove U1 channels with 3.3 V patterns offset by 10 ms. Five relay models switched 240 Ω loads on a 24 V RMS 60 Hz source and released. Zone 0 reached 68.49 mA coil current and 33.93 V peak across J1. A 1 GΩ numerical reference anchors AC common. Illustrative parameters only. No bench verification, actual motor, I/O expander logic or supply dynamics. Independent engine tests exercise shared pin current, relay release, scope expansion, current switches and behavioral sources. |
| Interaction | On an isolated X11 desktop, F9 ran the one-zone setup. Clicked J1 differential trace and sampled the sine wave with the cursor. Observed off, on and off intervals. Template editing, adding channels and choosing source modes by mouse, alternate menu paths and context actions remain unverified. |

### Repeated analyses and waveform comparison · Linux · 2026-12-14

[Altium analysis setup](https://www.altium.com/documentation/altium-designer/circuit-simulation/configuring-running) and [results](https://www.altium.com/documentation/altium-designer/circuit-simulation/results), reviewed 2026-12-14.

| Check | Evidence and remaining gaps |
|---|---|
| Design result | Power IO supply sweep yielded 1.125–1.375 V over five passes. Only endpoints failed the chosen range. ngspice tests ran a four-temperature sequence and checked deterministic R and C tolerances across repeated seeded runs. |
| Interaction | On a disposable X11 Power IO copy, pressed F9, selected pass 3 and observed PASS and 1.25 V on the schematic. On the private fixture selected the differential load voltage, added K1 current and Z0 drive via Add waveform, resized the window and clicked to compare all three at one time. Sweep creation by mouse, alternate menus, context commands and other platforms unverified. |

### Digital patterns and mixed-signal models · Linux · 2026-12-14

[Altium digital stimuli](https://www.altium.com/documentation/altium-designer/circuit-simulation/verifying-preparing-project), reviewed 2026-12-14. Copperfold uses voltage patterns and generic analog approximations.

| Check | Evidence and remaining gaps |
|---|---|
| Design result | Reopened Power IO buffer and verified 0101100 and separate rising/falling behavior. Six two-input gate tests exercised every binary input pair. Malformed bus words and duplicate bits rejected. A five-line bus drove all five private regression channels with a 10 ms stagger. All loads returned below 1 mV. Solver tests also covered an NJF and a source-tied NMOS. |
| Interaction | F9 on a Power IO copy restored input/output strips. Selected the Schmitt model again, retained mappings and review and ran again. Verified small capacitor formatting. On a private test copy, chose Project setups → Five-zones, pressed F9 and scrolled the five saved traces with the shared cursor. Bus editing, the MOS tie button, alternate context actions and other platforms remain unverified. |

### Project version control

2026-12-14 · Linux, isolated X11 desktop, disposable routed Power IO copies and local Git repositories. Public [external version control](https://www.altium.com/documentation/altium-designer/using-external-version-control), [Git workflow](https://www.altium.com/documentation/altium-designer/using-external-version-control/git), [Storage Manager](https://www.altium.com/documentation/altium-designer/using-external-version-control/storage-manager-panel) and [local release](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/design-release/local) checked on that date. See [scope and departures](version-control.md). No licensed session, production remote, Windows or macOS comparison. No dedicated keyboard bindings verified.

| Workflow | Design result | Documented interaction and recovery |
| --- | --- | --- |
| Add and commit | Created a repository from a Power IO copy, committed eight project and rules files, moved TP4, saved and committed just the schematic. Verified clean status with Git. Automated nested-repository test retained an unrelated staged file. A prior disposable Git checkout including the divider setup ran IO_IN at 1.25 V. | Clicked Version Control in Projects, Add Project to Version Control, typed a message and clicked Commit. Save All updated the count and the schematic showed M. Opened History & Version Control from the Project menu and from project and schematic context menus. New-project checkbox and PCB context entry unverified. |
| History and restore | TP4 position and connected wire vertices identified across the two commits. Restore left disk and HEAD clean. Undo returned the editor to the moved state. CLI git-status and git-compare confirmed branch and change list. | Project → History & Version Control → Show History, click revision, choose sheet, Restore revision and confirm, toolbar Undo. Reopened using project right-click and verified the changed sheet now appears first. PCB overview seen. Dense designs, nested geometry and MCP client use remain unverified. |
| Branches and integration | Automated local bare remote push, fetch, fast-forward and switch. Renamed TP4 to TP40, applied ECO, verified schematic and PCB map changes, cloned and reopened with zero pending ECO rows. Previewed and applied a three-way design change and undid it. Independent records combined, competing edits rejected. | Right-click schematic → History & Version Control → Branches & Remotes, created revb and verified HEAD. Remote actions, branch switching and applying a merge via desktop remain unverified. Divergence and actual Git merge commits require external Git. |
| Recovery and conflicts | While TP4 had an unsaved move, replaced the saved sheet with the baseline using external Git. Reload returned TP4 to baseline and the recovery manifest opened via CLI. Session tests preserve both designs and reject Save All and Save Document. Git tests reject stale review and partial staging and stage a chosen conflict version with backup. | Projects → Version Control showed an external-change warning. Clicked Back Up Edits & Reload, confirmed, observed backup path and cleared undo. Whole-file conflict buttons unverified in desktop. Missing files and projects unable to load require external repair. |
| Manufacture | Test generated a release from a tagged clean commit, checked the source round trip, receipt, Gerbers, drill entry, BOM and placement. | Release → Create Tag on revb verified with Git. Folder picker, release confirmation, output inspection through the desktop and alternate entries remain unverified. |

### Engineering readiness rehearsal · 2026-12-14

Linux, disposable copies of the private regression project. [Relief references](polygon-pours.md#pad-relief-orientation--2026-12-14) and [rules](rules.md#production-rehearsal--2026-12-14). This is evidence for starting design work, without any hardware release.

- Import and checks. Reimported both designs, compared all 160 connected groups in each against the existing independent pad tables, checked the 39 changed pads, 18 U1 pins and 15 calls. The archived bottom copper connects J11 B1 diagonally. Axial relief failed. After the round-pad correction the original routed board passed DRC and the independent plot checker without an added link. Power IO regression tests cover explicit angle, connected NC, mixed output drivers and zero-spacing contact.
- Simulation. Compared all five corrected model assignments to the package crosswalk. Replayed both scoped experiments. The two model setups produce about 1.81 and 68.49 mA peak respectively. This is simulation evidence only. The physical part, load and assumptions require independent verification. A reviewed flag alone does not verify a package.
- Revision and routing. Executed a new top-layer connection between D26 and R89 on a B copy. W_CALL changed from three groups to two. Save, reopen, comparison, historical restore and undo passed on the 208-part project. ERC and ECO remained empty. The release action rejected all 18 remaining open nets. Completing layout and resolving hardware decisions belong to the separate board project.
- Manufacturing. On an A copy synchronized the two USB port directions, enabled BOM and placement, committed and generated a local tagged test package. Reopened source, verified source and output hashes, parsed nine Gerbers (bottom paste empty as in archive), 284 plated operations and five nonplated holes. Gerbonara and Shapely confirmed 833 terminals on 160 nets. Placement output contained 208 records. The positive test is independent of the actual circuit's suitability.
- Interaction. Engine, CLI and Git operations on disposable copies. Desktop gestures for these exact edits and verification on other platforms remain untested. No changes to the hardware repository, production routing, order or publication.

Final Linux verification on 2026-12-14 with the authoring build repeated the 833-terminal connectivity check and reproduced all nine Gerbers from the tagged rehearsal source byte for byte. Original A reported four USB interface findings and no DRC findings. Original B reported zero ERC findings and 18 unrouted-net findings. All 19 simulation tests passed with ngspice enabled. Hardware repository status stayed clean.

### Mechanical inspection and STEP · 2026-12-14 · Linux

[Specification, dated public sources and differences](mechanical.md). Desktop checks used isolated X11 software rendering and disposable project copies. No live Altium comparison.

| Task | Design result | Interaction and recovery |
| --- | --- | --- |
| Acquire and align | A fresh official LibrePCB Base preview returned the STEP member on both footprint options of Resistor 0402 (01005). CLI attached an 0805 file to R1 as an intentionally mismatched test for the Power IO 0603 footprint. Project serialization, invalid model rollback and Undo/Redo passed. | Clicked the rendered R1, opened 3D Body, picked a vertex, snapped XY to a pad, applied to footprint and used Save All. Reopened the copy in a new process. Native file picker and Component Editor STEP entry remain unverified. |
| Inspect a populated PCB | The 270 × 135 mm test assembly showed 139 fitted models and 69 missing from 208 placements. Variant exclusion tested in engine. | Opened PCB from Projects, pressed 3, then 2, used View → 3D Layout Mode. Verified Shift+right drag, right pan, Page Up, Perspective and Shift+Z on Power IO. Ctrl+M showed the picks and XYZ deltas on the private fixture. Reports entry, right-click and Escape exercised. Other alternate keys and context menus unverified. |
| Screen clearance | Saved 1.73 mm thickness on Power IO, observed it after reopening and in CLI. Tests cover height, stacked bodies and DNP. Private regression flagged C9 and R79. Independent Open Cascade distance was 3.386 mm, confirming a bounding-box false positive. | Changed Thickness in Checks, applied rules, saved, reopened Checks and read the value. Other limit fields and navigating the missing list remain unverified. |
| Exchange | CLI generated a STEP assembly from the saved review copy. Open Cascade 8.0.1 read a single root and validated all 140 solids, including the board. Sampled void at centers and 1.59 mm radius and substrate at 1.61 mm for all four mounting holes. All 139 supplied models used source B-reps. The second export was byte-identical. | CLI path exercised. Desktop save dialogs, FreeCAD application, Windows and macOS remain unverified. No USB connector model or enclosure fit certification. |

### PCB orbit responsiveness · 2026-12-14 · Linux

Reference checked 2026-12-14 against [Altium 3D view controls](https://www.altium.com/documentation/altium-designer/pcb/3d-view). Tested on a disposable private regression copy in isolated X11 with the llvmpipe Vulkan software adapter.

| Check | Evidence |
| --- | --- |
| Design result | The wgpu viewport displayed the full assembly with 69 missing and one potential conflict before and after orbit. Selected K2 on the rotated view. The highlight followed K2 in perspective and Ctrl+M resolved two visible surface points and XYZ differences. Camera tests cover the board-plane anchor, projection inversion and center fallback. No project writes. |
| Interaction | Entered by opening PCB1 and pressing 3. Shift+right drag rotated the board through intermediate views. Layers identified the adapter as software Vulkan. The cursor pivot uses the top board plane within the rectangular board bounds. Directional sphere, axis locks, physical GPU performance, other platforms and alternate entries on this revision remain unverified. |

### Standard 3D angles and projection · 2026-12-14 · Linux X11

Checked [Altium 3D navigation and projection](https://www.altium.com/documentation/altium-designer/pcb/3d-view) on 2026-12-14. See [shortcut table and differences](mechanical.md#standard-angles).

| Check | Evidence |
| --- | --- |
| Design result | On a disposable Power IO board, captured the same shallow front view in [perspective](../verification/pcb-views/perspective.png) and [orthographic](../verification/pcb-views/orthographic.png). Only perspective narrowed the distant edge. Tests cover equal isometric axis lengths, projection preservation, convergence, principal-angle snapping and keypad versus number row. No design edits. |
| Interaction | Opened PCB and pressed 3. With Num Lock enabled, Num 7 aligned front, Ctrl+Num 3 showed a side elevation, Num 0 restored isometric and number-row 0 restored top. Opened View → 3D View Control and chose Isometric. Used the toolbar selector and a front preset, then 2 and 3. Perspective stayed selected. Other key and menu combinations, Num Lock off, Windows, macOS and an Altium session remain unverified. |

### Import footprint reference orientation · 2026-12-14 · Linux

[Source rules and Altium references](kicad-project-import.md#footprint-reference-orientation--2026-12-14).

| Check | Evidence |
| --- | --- |
| Design result | Compared an independent KiCad CLI 10.0.6 front silk SVG of the KiCad 9 private regression board with the first glyph stroke direction of each visible reference after native reopen. All 204 matched. Applied 37 horizontal and nine vertical corrections to a separate mechanical review copy. No other design data changed. Output generation passed. Checked the top silk Gerber for positive X strokes in all six R49–R54 labels. Tests cover both sides, four component rotations, center preservation and explicit opt-out. |
| Interaction | Opened the corrected review copy on isolated X11, double-clicked PCB1, pressed 3 then 0 and zoomed with Page Up. The six references above D9–D11 were upright together. Used the shared import engine directly. Import Wizard entry and other platforms were not exercised for this fix. |

### Imported board graphics · Linux · 2026-12-14

[Public Altium references and supported geometry](kicad-project-import.md#board-artwork--2026-12-14).

| Check | Evidence |
| --- | --- |
| Design result | Restored nine source polygons alone to a private regression review copy and checked full state equality after native reload. Gerbonara comparison retained prior top regions and added 2,915 positive regions. Bounds agree with source within 0.0005 mm and summed areas were 25.6724 vs 25.6626 mm² after micron plotting. Synthetic dual-instance test covers rotated back artwork with a cutout, front board polygon, component count and persistence. |
| Interaction | On isolated Linux X11, double-clicked PCB1 in Projects, saw the syringe in 2D, pressed 3 then 0 and zoomed with Page Up. Top view showed the syringe, barrel openings and spray beside the title. Direct Place → Graphics, context menu, P then H, placement preview, cancel and Union editing remain open. Alternate view entries unverified. |

### Editable PCB graphics · Linux · 2026-12-14

[Reference documents and interaction differences](board-graphics.md) and [ADR 0024](../adr/0024-board-graphics.md).

| Check | Evidence |
| --- | --- |
| Design result | On a disposable routed Power IO project placed a C from a synthetic SVG, dragged and rotated it onto copper, added a separate overlay C and copied the copper to top mask. Saved, reopened and inspected in 3D. Gerbonara independently read six identical top copper and top mask regions, zero bottom mask regions. DRC was clean. Regression tests cover four formats, transparency, bottom copper/mask plot isolation, collision, edge clearance, persistence and undo. A fresh private regression translation grouped the syringe into one graphic with all 3042 prior triangles unchanged. |
| Interaction | On isolated Linux X11 exercised Place → Graphics, right-click → Place → Graphics and P then H. Verified first corner prompt, rubber band, opposite corner dialog, typed SVG path, Enter, preview, OK, drag, Enter and double-click editing, rotation, layer selection, aligned copy, Delete, Ctrl+Z, Ctrl+S, reopening, 3 then 0, and Escape cancellation. Fixed missing pad display during placement. Final build rechecked active copper default and cancellation. Native Browse, width control and Edit Graphic list unverified interactively. Windows, macOS and live Altium comparison unverified. |

## 2026-12-14 · Electrical validation and batch DRC audit

Public references reviewed 2026-12-14 include [schematic validation](https://www.altium.com/documentation/altium-designer/schematic/design-validation), [board verification](https://www.altium.com/documentation/altium-designer/tutorial/verifying-board-design) and [PCB rule types](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types). See [rule coverage](rule-coverage.md) for individual gaps. Desktop evidence below uses disposable routed Power IO copies on Linux X11 with software Vulkan. Alternate shortcuts, context menus, the Error Reporting editor, other platforms and direct Altium interaction remain unverified in this run.

| Task | Design result | Interaction result |
| --- | --- | --- |
| Validate schematic | An isolated wire produced one ERC_FLOATING_WIRE warning. Engine tests cover 144 ordered pin combinations, report modes and repairs. | Project → Validate Project opened Messages for the warning and indicated two omitted rules. |
| Check PCB and recover | At 0.05 mm, a planted overlay/mask collision plus 12 existing collisions produced 13 findings. Hiding the original designators isolated one finding at 0 mm. Moving the opening and rerunning gave zero findings at revision 1, with eight checks omitted. | Tools → Design Rule Check showed polygon clearance, footprint keepout and unset limits. Run Design Rule Check displayed results. Double-click located the collision. Dragged the opening away and used Run DRC in Messages. |

### 0.3.0 candidate rehearsal · 2026-12-14

Linux X11 with software Vulkan on disposable copies. See the [verification record](../verification/0.3.0/README.md), [simulation](simulation.md), [mechanical interaction references](mechanical.md) and [desktop specification](ui.md). No new Altium comparison. Other platforms, shortcuts and alternate entries remain unverified unless explicitly listed.

| Task | Design outcome | Interaction exercised |
| --- | --- | --- |
| Simulation | Power IO sample 30 returned 0.846733 V at 1 kHz. | F9 on schematic opened Results. Clicked the plot to inspect the sample. |
| 3D | Power IO reported all 17 missing bodies. A separate copy with one linked body reported 16. | Opened PCB, pressed 3, orbited by left drag, selected Perspective and Isometric, zoomed and returned with 2. Repeated transitions on a 208-component design. |
| Connected placement | TP3 retained its tracks, reverted on undo and persisted after saving and reopening. | Dragged pad, used Ctrl+Z, requested window close, cancelled, undid, moved again and chose Save at close. |
| Fabrication | Ten identical files including manifest via desktop, CLI and MCP in the same revision. | Opened fabrication.edaoutjob from Projects, scrolled to Output Container and clicked Generate content. |

### 2026-12-15 · Schematic power ports

[Altium schematic connectivity](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity) checked 2026-12-15. See [power ports](power-ports.md) for differences. Linux X11, software Vulkan. No licensed Altium session.

| Task | Design result | Interaction result |
| --- | --- | --- |
| Place and edit power ports | Reopened a disposable sheet with the renamed rail, GND, AGND, chassis, earth and a rotated flag. Wire vertices matched the rail and flag anchors. Tests cover exact names across two sheets and a real pin pair on each net. | Place → Power Port presets, Ctrl+W snapping, Space on a flag, Esc, double-click, Properties name edit, Enter and Ctrl+S exercised. Context menu, Tab and reverse rotation remain unverified. |
| Import, convert and verify | Fresh disposable import preserved physical memberships and an empty ECO. Converting existing global labels on a separate copy preserved PCB bytes and reopened with an empty ECO. Regression tests check BOM equality, undo, flags at crossings and detached anchors. | Inspected the imported child sheet in the desktop. MCP placement, rotation, rename, conversion, save and reopen exercised. Desktop conversion menu and other operating systems remain unverified. |

### 2026-12-15 · Movable schematic text

Linux X11 with software Vulkan, disposable Power IO preview copy. Public [parameters](https://www.altium.com/documentation/altium-designer/schematic/parameters) and [connectivity](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity) reviewed 2026-12-15. No licensed comparison.

| Task | Design result | Interaction result |
| --- | --- | --- |
| Position component text | U1 reference and value moved independently and retained their new locations after Ctrl+S, close and reopen. Engine test covers rotated, mirrored placement, unchanged wires and PCB, reset and undo. | Dragged directly from each text and released on canvas. Double-clicked the moved U1, chose Auto-position designator in Properties and verified only U1 returned. Ctrl+Z restored the moved reference. Direct gesture only. Escape and outside release unverified. |
| Position rail captions | GND extended down and -5V up. Both names reopened beside their stationary glyphs. Rendering test covers all seven styles and rotated offsets. MCP smoke checks anchor preservation and reset. | Place → Power Port, click, Esc, then drag each name and release. Independent caption motion is a Copperfold extension. Context placement, flag text drag and caption reset through Properties unverified. |

### 2026-12-15 · Temporary caption grid override

[Altium schematic shortcuts, Grids](https://www.altium.com/documentation/altium-designer/shortcut-keys/schematic-editors) reviewed 2026-12-15. Linux X11, software Vulkan, disposable Power IO preview copy.

| Task | Design result | Interaction result |
| --- | --- | --- |
| Fine-position schematic text | U1 designator and GND caption saved off-grid. U1 value snapped back to the 0.5 mm grid. All three reopened in place. | Held Ctrl+Shift before dragging GND and pressed it during U1 reference drag. At a fixed pointer the value preview moved off-grid, then returned to its original snapped position on key release. Mouse release committed each preview. Direct gesture, no menu entry. Flag caption and other platforms unverified. |

### 2026-12-15 · Schematic zoom and caption clearance

Public [placed components](https://www.altium.com/documentation/altium-designer/schematic/placed-components) and [parameters](https://www.altium.com/documentation/altium-designer/schematic/parameters) reviewed 2026-12-15. [Rendering policy](schematic-symbol-rendering.md#zoom-and-legibility) is an engineering choice. Linux X11, software Vulkan, 1440×960, disposable Power IO preview copies.

| Task | Design result | Interaction result |
| --- | --- | --- |
| Keep text clear at different zoom levels | Before correction, U1's value crossed the body after two zoom-out steps. Repeating placement with the new renderer kept the gap through page fit and reopen. Regression test compares automatic designator, manual long value and ground caption bounds across six scales. | Page Up four times, Ctrl+Shift drag value beside U1, Ctrl+S, Page Down four times, reopen and zoom in. Main captions readable at page fit on this display. Small pin numbers require closer inspection. Wheel zoom and other display densities unverified for this check. |

### 2026-12-15 · Move an entire schematic with hierarchy

Linux X11, software Vulkan. Reviewed [Altium shortcuts](https://www.altium.com/documentation/altium-designer/shortcut-keys/schematic-editors) and [selection movement](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques) on 2026-12-15.

| Task | Design result | Interaction result |
| --- | --- | --- |
| Move the active sheet drawing | A disposable hierarchical project reproduced the failed drag when ports were omitted. After correction every port, component, label, junction and wire vertex reopened with one common displacement. Pin bindings matched and only the child document changed. Engine tests cover a wired parent/child pair, cross-sheet rejection and undo. | Rectangle selected wired ports. Dragging by a component and releasing moved the group. Ctrl+Z restored it. Ctrl+A then dragging by a port and Ctrl+S succeeded. Power IO preview copy exercised Edit → Select → All, drag, release and undo. Shift-click and context-menu equivalents unverified. |

### 2026-12-15 · Drag a connected schematic section

Linux X11, software Vulkan, disposable project copies. Reviewed Altium's public [editing commands](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques), [shortcuts](https://www.altium.com/documentation/altium-designer/shortcut-keys/schematic-editors), [preferences](https://www.altium.com/documentation/altium-designer/preferences/schematic) and [connectivity feedback](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity) on 2026-12-15. See [connected drag](connected-drag.md) for departures and routing limits. No live Altium comparison.

| Task | Design result | Interaction result |
| --- | --- | --- |
| Drag a section across fixed wiring | Power IO preview kept the selected LED section together and rerouted its boundary with right angles. A separate hierarchical child sheet saved and reopened with the moved section, clean ERC and zero ECO rows. | Box-selected D2, wires and labels, dragged by the body, saw a green check, released, dragged back and saved. Ctrl at pickup displayed Move Selection. On the child sheet, undid one drag, moved a larger section including a port and wires, then used Ctrl+S. Shift-click on captions and alternate context-menu entry unverified. |
| Reject or cancel a trial | Moving the LED section onto a supply produced a blocked drop with no revision. Canceling a valid preview left the drawing unchanged. | Saw red circuit highlights and warning on the invalid path. Tested release and Escape on separate trials. Edit → Move → Drag Selection showed a valid preview, left click placed and Ctrl+Z restored it. Right-click canceled a subsequent pickup without opening a menu. |
| Restore wire geometry | Across five sheets, 102 of 102 MCP translations of 3–67 objects succeeded and immediate inverse translations restored the original geometry and bindings. The larger 60-case batch also checked moved bindings and orthogonality. | Exercised undo through the shared engine. Desktop reversal exercised on Power IO. Exact reversal after intervening edits or reopen is outside this guarantee. |

### 2026-12-15 · Position schematic captions as a group

Linux X11, software Vulkan, disposable Power IO project. Reviewed Altium's [selection filter](https://www.altium.com/documentation/altium-designer/selection-filter) and [schematic preferences](https://www.altium.com/documentation/altium-designer/preferences/schematic) on 2026-12-15. See [caption controls and differences](connected-drag.md#move-captions-together).

| Task | Design result | Interaction result |
| --- | --- | --- |
| Move captions independently of circuitry | Four designators moved while symbols and wires stayed fixed. One undo restored all four. A second move persisted through save and desktop reopen. Engine test covers mixed designator, value and rotated power captions, invalid group rollback, persistence and undo. | Properties → Selection Filter → Designators, box across wired components, drag outlined caption and release, Ctrl+Z, repeat and Ctrl+S. Values → Ctrl+A outlined 17 captions. Directional filtering and spacing unit-tested. Shift-click, Escape and power caption group pickup unverified in desktop. No dedicated menu or context-menu entry for caption groups. |
| Move electrical labels | Four GND labels moved together and the wires extended at right angles. | In Objects mode boxed the labels, dragged by one label and released. Used Ctrl+Z. Menu and context alternatives unverified for this selection. |

### 2026-12-15 · Schematic appearance and net colors

Linux X11, isolated software Vulkan desktop, disposable fixture copies.
[Public Altium references and behavior](schematic-colors.md#public-references-reviewed-2026-12-15)
reviewed 2026-12-15. No live Altium comparison. Other platforms and alternate
menu, context and keyboard entries not explicitly exercised remain unverified.

| Task | Design result | Interaction result |
| --- | --- | --- |
| Read and customize Power IO | Saw pale yellow bodies. Changed U1 fill to #99FFCC and saved. Automated round trips, transformed paste and undo preserve overrides and electrical state. | Double-clicked U1 and used Properties → Local Colors and hex entry. Opened Preferences → Schematic → Colors. Page reset, full palette editing, library graphic and individual wire and label pickers unverified in desktop. |
| Recover prior imports | Private five-sheet fixture recovered 11 areas among 153 symbols. Schematic, PCB and ECO count unchanged. Second scan found no further candidates. Root fill pixel count matched on reopen. | Tools → Restore KiCad Symbol Fills, paste source path, Scan, review, Restore, Ctrl+Z, Ctrl+Y, Save All, close and reopen passed. File picker unverified. |
| Highlight a net | Red followed +5V branches on Power IO. Engine tests isolate two channels sharing one child, persist scoped color and verify clear. | View → Set Net Colors → Red, click wire, Esc, F5 off and on passed. Pin and identifier hits, disabled-display prompt, custom colors, right-click finish and clearing via menu unverified visually. |
| Transfer to PCB | One +5V color change for eight pads. Routed red pixels measured 6734, 0, 6734 across visibility toggles. Engine tests preserve net identity and board geometry. | Design → Update PCB Document, validate, execute, observe Done, close, PCB F5 twice and Save All passed. Unrouted lines and pours unverified visually. |

Installed KiCad corpus comparison with the prior build found 356 imports,
17 library-preview failures and one missing footprint in 374 cases, no
regressions. This checks import acceptance, not visual fidelity of every symbol.

### 2026-12-15 · Mixed-library symbol normalization

[Scope and public references](schematic-colors.md#symbol-fill-normalization).
Copperfold extension. Linux X11 with software Vulkan on disposable routed
Power IO copies. Added the CF-D2 fixture, two renamed variants with omitted
fill attributes, the 74HC02 library fixture and LibrePCB BC817. No licensed
Altium comparison. Other platforms and unlisted alternate entries unverified.

| Task | Design result | Interaction result |
| --- | --- | --- |
| Edit a library graphic | CF-D2 appeared filled after Save All and reopening. Multi-unit engine test changed one gate independently. EasyEDA fixture identified a hollow body. | Components search, right-click CF-D2, Edit Symbol Appearance, Body fill and Apply passed. Inspected skipped BC817 in review. Individual line click and alternate unit selection unverified in desktop. |
| Review mixed definitions | Two unknown rectangles suggested. Known hollow initially excluded. Saved batch changed only the symbol library and its history. Engine tests preserved schematic, ERC, BOM, PCB, connectivity and ECO. | Tools → Normalize Symbol Fills, inspect previews, exclude one, Cancel, retry, Apply, Ctrl+Z, Ctrl+Y and Save All passed. Checked source hollows separately, filtered by name, observed hidden selection warning and used Uncheck all. |
| Concurrent change and refresh | Stale edit rejected. Engine tests verified rollback, matching reimport after reopening, updated digest, explicit unfill and changed geometry and pin rejection. | A CLI import in the same desktop session disabled Apply with a reopen instruction. Esc and reopen passed. Source conflict message tested in engine only. |

The installed KiCad comparison found 356 imports, 17 preview failures and one
missing footprint in 374 samples, no import regressions. Rendered 477 drawings
including units and styles. Of 453 drawings with known backgrounds removed in
memory, 403 produced a correct suggestion, 50 were missed and none proposed an
incorrect primitive. Counts measure drawings with a match, not every filled
region. A collapsed rectangle initially generated invalid mesh coordinates.
The renderer now skips zero-length outline edges.

The local LibrePCB collection rendered 1,625 device previews, including 1,479
opt-in hollow candidates. Another 212 devices could not resolve into a complete
part. Devices may share artwork. These automated checks verify renderable
geometry and classification, not human review of every drawing.

### 2026-12-15 · Enclosed symbol bodies drawn with separate strokes

[Public references and recognition rules](schematic-colors.md#symbol-fill-normalization).
Copperfold extension. Linux X11, software Vulkan, disposable private snapshot.

- **Design result** — 17 rectangular library definitions recognized, 15 placed
  and two unused. Reopening verified the change was limited to perimeter ink.
  Identical schematic, PCB, BOM, ERC and ECO row count. Tests cover reordered
  and reversed sides, interior details, reimport, explicit removal, undo,
  one-unit gaps, inconsistent widths, disconnected leads, ambiguous edges
  and an opt-in concave outline.
- **Interaction** — Tools → Normalize Symbol Fills displayed the joined
  rectangle and preserved internal marks in the preview. Apply, Ctrl+Z,
  Ctrl+Y, Save All and inspection of the filled sheet passed. Repeated
  review reported no remaining suggestions. The Components context path
  and manual nonrectangular selection were not exercised for joined bodies.

Repeated both rendering suites with the same 477 KiCad drawings and 1,625
resolved LibrePCB devices. No new mismatches or invalid meshes.

### 2026-12-15 · Preserve IEC resistor outlines

[Normalization rule and reference](schematic-colors.md#symbol-fill-normalization).
Linux X11 on a disposable Power IO project with an R-prefixed variant of the
two-pin KiCad sample.

- Design result — engine tests exclude generated, imported and separate-side
  resistor outlines, allow explicit edits and retain eligibility of an
  unrelated two-pin rectangle.
- Interaction — Tools → Normalize Symbol Fills, search and select the sample.
  Both previews remained hollow, the exclusion reason appeared and Apply
  was disabled. Cancelled with Esc. Source recovery entry unverified in desktop.

### Straight wire cleanup · Linux · 2026-12-15

[Reference and scope](connected-drag.md#straight-runs). Design check — connected_drag covers three records, reversed order, repeated translations, undo/redo, overlap, opt-out and deletion of a T branch. Interaction check — isolated X11 Power IO copy, Ctrl+W, two separate straight placements joined end-to-end, Esc, select first half, both outer handles highlighted with no middle handle, Ctrl+S succeeded. Alternate menu entry unverified.

### Generated resistors · Linux · 2026-12-15

[Altium schematic editing](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques) provides the reference for symbol transforms. No universal resistor glyph requirement established. Copperfold display choice under Preferences → Schematic → Graphical Editing defaults generated two-pin R symbols and the fixed resistor template to ANSI zigzag. IEC draws a transparent rectangle. Preserve authored library art. Design check — both axes and IEC closure tested, no project edit. Interaction check — reopened isolated Power IO copy, Page Up on R1 showed zigzag between numbered pins, previous joined wire remained selectable. Preference switch not exercised interactively.

### Sheet ports · 2026-12-15 · Linux

[Altium circuit connectivity](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity) documents anchored rotation and X/Y flips. Copperfold uses these gestures on hierarchical ports while placing or selected. X reverses horizontal direction, Y vertical. Space rotates counterclockwise and Shift+Space clockwise. **Properties → Point toward** also offers Auto, resolving from a connected wire end or pin. Port name and polygon scale together. Facing is independent of I/O type. This does not introduce Altium's separate flat off-sheet net scope.

Design check — hierarchical Power IO, all four directions and Auto survived native save/reopen with identical anchor and compiled connectivity. Optional terminal field 6 absent means Auto. Interaction check — opened IO.edasch in an isolated X11 copy, zoomed three steps, clicked IO_OUT body, X then Space, saw the vertical port at the original wire tip and saved with Ctrl+S. Property and floating placement alternatives unverified.

### Wire editing · Linux · 2026-12-16

W03 follow-up. [Specification and public references](schematic-wiring.md) reviewed 2026-12-15. Desktop checks on disposable Power IO and two-sheet Power IO copies using isolated X11 and software Vulkan. No live Altium comparison.

| Workflow | Design result | Interaction and recovery |
| --- | --- | --- |
| Straight run cleanup | Split an actual R1 lead, moved R1 four times, saved and reopened. One two-point run remained. An explicit overlap test preserves the existing ID. | Selected two separately drawn pieces as one run. After reconnection at zoom, the inline vertical pieces also had no intermediate handle. Undo/redo covered in engine tests. |
| Pick and slide | A straight run slid into a U with fixed endpoints. Engine checks keep the TP4 label and branch tips attached. | Dragging a previously unselected test wire translated the whole line. Dragging the selected line moved its segment. A second click on the middle span produced red handles. Delete left both side legs. |
| Branch-limited deletion | Engine tests remove spans across two wires in one undo, stop at a T, reject stale spans and merge after branch removal. | Single-span Delete verified above. Shift multi-span pickup and right-click deletion unverified in the desktop. |
| Vertex and endpoint edits | All four rectilinear endpoint cases restore a single edge when returned. Non-axis crossings remain separate until contacted. The test checks the junction and compiled groups after reopening. | Right-click on the second bend opened Edit Wire Vertex 2 with row 2 selected. Dragging the right tip to an existing wire snapped and produced an orthogonal join. Initial check found a diagonal spur, corrected and retested at four zoom steps. Held Delete and insertion dialog application unverified. |
| Manual placement | Tests cover mode cycling, both corner styles, arbitrary angle projection and saved angled geometry. | Ctrl+W, Place → Wire and canvas Place → Wire exercised. Shift+Space cycled modes. Space reversed the initial direction, Enter fixed the solid leg and the dashed leg followed. Shift+E changed snap status. Backspace, Esc and right-click recovery exercised. Active bar and P,W not rechecked. |
| Auto Wire | Tests route around a sheet symbol and a label, vary crossing cost and reject an enclosed destination. | Preview detoured around TP3. Tab exposed Auto Wire settings, Esc resumed, clicked to place and reopened the saved result. Bounded search may need waypoints. Timeout and continuous crossing controls remain open. |
| Generated resistor preference | R1 retained its electrical pins with the user display override. | Follow-up to the initial zigzag test. Preferences → Schematic → Graphical Editing → IEC rectangle → OK showed an unfilled rectangle on zoom with no project edit. |

Other differences include vertical-offset slides for angled segments, axis-only Break Wire gaps, no SCH List editing and incomplete multi-branch reflow. No Windows or macOS interaction run for this sequence.

## Offline generic components · 2026-12-16

W02, W04, W06, W07, W09 and manufacturing outputs. Public [Components panel](https://www.altium.com/documentation/altium-designer/schematic/searching-placing-components) and [generic templates](https://www.altium.com/documentation/altium-designer/components-libraries/generic-components) reviewed 2026-12-16. See [local scope and differences](generic-library.md). No live Altium comparison.

| Check | Linux evidence | Remaining differences |
| --- | --- | --- |
| Design result | On a disposable Power IO copy, placed R2 at 20k, changed 0603 to 0805, reviewed, undid, redid, saved all and reopened. Properties retained the reviewed 0805 binding. The real stdio MCP smoke test also searches, places, edits and reads back ratings. Engine tests cover identity, rollback, incompatible edits, stale sourcing, separate BOM groups and 213 generated and independently editable combinations. | Nominal patterns need device-specific review. No per-manufacturer qualification. |
| Interaction | Linux X11 under Xvfb. Clicked the right Components tab, typed 20k and clicked the resistor tile. Inspected previews, placed, selected on canvas, opened Properties and Configure Generic. Used package dropdown, review checkbox, Apply, Ctrl+Z, Ctrl+Y and Save All. Matched the offline 0603 YAGEO example, returned to review, rotated with Space, clicked twice and saw two red placeholders. Esc ended repetition. Canceling 555 placement before the first click left revision and part count unchanged. | Local tiles and explicit review replace Workspace provisioning and mandatory manufacturer replacement. Separate menu and context entries, tile drag, Tab, online distributor accounts, Windows and macOS unverified. |
| Circuits | `crates/eda-engine/tests/generic.rs` builds timer, regulator, relay driver, amplifier and logic fixtures. Clean ERC, ECO, placement, save/reopen, empty repeat ECO, BOM and output bytes checked. ngspice exercised the 555 oscillator and operating points near 5, 5, 2 and 5 V respectively. A separate RC fixture routed three nets, reopened, passed DRC and generated Gerber and NC drill outputs with passed validation. | The five larger fixtures are unrouted and exercise output generation with outstanding DRC. Circuit tests run through the shared engine. Only the Power IO interactions above were exercised in the GUI. |

### W02 · Generic symbol display modes · 2026-12-16

[Altium display modes](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol) reviewed 2026-12-16. [Supported families and inheritance](generic-library.md#display-modes).

| Check | Linux evidence | Limits |
| --- | --- | --- |
| Design result | Two identical NANDs on a disposable Power IO copy reopened with separate IEC and ANSI presentations. Engine tests compare pins, identity and simulation metadata in all 97 families, validate custom copies and verify identical BOM grouping. A routed RC override retained compiled nets, symbols, board, empty ECO and clean DRC after reopening. MCP smoke covered placement, edit and standalone Mode. | No live Altium comparison or external standards certification. |
| Interaction | X11 under Xvfb. Searched NAND in Components, selected ANSI in the tile dialog, inspected both previews, placed twice and exited with Esc. Selected one body and changed Properties → Mode to IEC. Save All and reopen retained the override. Set it to Default, changed Graphical Editing from IEC to ANSI, and observed inherited updates. Ctrl+Z restored the explicit IEC override. | Graphical Editing default is a local extension. Altium library editor mode commands, other menu and context paths, Windows and macOS unverified. |

### 0.4.0 candidate verification · 2026-12-16 · Linux X11

| Workflow and public reference | Design acceptance | Interaction acceptance |
| --- | --- | --- |
| [Components panel](https://www.altium.com/documentation/altium-designer/schematic/searching-placing-components) and [symbol creation](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol), reviewed Dec 16 | 97 families, 213 combinations, 61 patterns. Compared alternate artwork, checked pin counts and pad margins. [Evidence and exceptions](../verification/0.4.0/README.md). | On Power IO copy, Components → search nand → tile → review → Place → Space, X → click → Esc, rotated symbol visible, Undo removed and Redo restored. Retested Place after fixing checkbox layout. Local review is a Copperfold extension. Alternate menu and context entries unverified. |
| [Wiring](schematic-wiring.md), reference reviewed Dec 15 | R1 drag stretched the attached wires. Undo and redo, saved and reopened with clean ERC. | Dragged the body horizontally. Ctrl+W, two clicks and Esc twice left a short wire. Undo and save removed it. Other placement entries unverified in this run. |
| [Generic RC](../verification/0.4.0/README.md), internal regression | From blank through ECO and routing via engine, native reopen, clean ERC/DRC, empty ECO, AC response and CAM export. | Opened a copy, F9 on Sheet1, clicked the OUT curve at sample 30 and inspected the result with the sheet visible. Menu, context and full manual capture through routing unverified. |
| [Magnetic symbol artwork](generic-library.md#magnetic-symbols--2026-12-16), Dec 16 | Reviewed all four families on atlas pages 2–3. Regression checks verify circular radius, apex, shared endpoints and lead contact on each winding. | Linux Power IO copy, Components → search choke → common-mode choke tile. Inspected preview, checked review, clicked Place and clicked sheet. Esc ended repeat placement. Page Up showed smooth turns at high zoom. Ctrl+Z removed the choke. Other entry points and manual placement of the other three families unverified. |
| [Logic and wave artwork](generic-library.md#logic-and-wave-artwork--2026-12-16), Dec 16 | Atlas pages 5 and 9 reviewed. Tests check radii, plateaus, lead contact and the wave center join. | Linux Power IO copy, Components → search xnor → tile → review → Place → sheet click → Esc. Page Up confirmed both input numbers clear the curves and the inversion bubble meets the output. Also checked NAND preview. Other entries and manual fuse and AC placement unverified. |
| [Resettable fuse](generic-library.md#resettable-fuse--2026-12-16), Dec 16 | Only the resettable fuse changed among 158 atlas entries. Test confirms one additional PTC mark per mode and identical pin anchors. | Linux Power IO copy, Components → search reset → Resettable fuse → Mode → IEC. Verified both previews and unchanged 1812 pattern. Other entry points and placement unverified in this check. |
| [Relay coils](generic-library.md#relay-coils--2026-12-16), Dec 16 | Compared all atlas entries. Only the three ANSI relay drawings changed. Tests check four joined turns and contact with both leads. | Linux Power IO copy, Components → search relay → SPST NO → review → Place → sheet click → Esc. Page Up showed four round turns. Separate gap at high zoom, pin 1 crowds the plus sign and pin 3 overlaps the switch blade. SPDT and DPDT desktop placement and other entry points unverified. |
| [Generic Footprint Wizard](generic-library.md#footprint-wizard), [Altium library wizard](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint) and [Paste Array](https://www.altium.com/documentation/altium-designer/pcb/placement-editing-techniques) reviewed Dec 16 | A header edit preserved a second instance and the PCB until ECO. Applied ECO and reopened to an empty comparison. Separate slot and non-plated hole reached distinct drill outputs. MCP preview, place, edit and reopen passed. | Linux X11 Power IO copy, Components → Pin header → Footprint Wizard → 5 columns × 2 rows → By column → review → Place → click → Esc → Save All. Reopened J4 via Properties → Configure Generic. 1.27 mm triggered overlap and removed Apply. 2 mm restored preview, cleared review and warned of ECO. Reviewed, applied and saved. Inline extension. Standalone library Tools and context entries, circular arrays and IPC generation deferred. See the [wizard milestones](../plans/footprint-wizards.md). |
| [HTML simulator](generic-library.md#api-and-interactive-atlas), Copperfold extension Dec 16 | Headless Linux Chrome compared pad order, centers, size and drill to 61 native patterns. | Preset selector, 2 × 5 example, circular and elongated ovals, invalid pitch and recovery, two banks exercised. Changes are browser-local. No live project write. |
| [M1 extended arrays](generic-library.md#extended-array-placement--2026-12-16), [Altium Paste Array](https://www.altium.com/documentation/altium-designer/pcb/placement-editing-techniques), Dec 16 | Linux X11 Power IO copy saved a 5 mm ring with site 3 omitted. Native tests check clockwise quadrants, rotated rectangles, staggered A2/B1, omitted sites and duplicate names. Debug 32 × 32 part preview 23 ms, edit 61 ms, save plus reload 184 ms on this host, one sample. Chromium checked ring and stagger. | Components → header → Footprint Wizard → Circular → Count 8. Invalid omission 9 blocked Place, correcting to 3 restored seven pads. Review → Place → sheet click → Esc → Save All. Inline extension, no clipboard context or shortcut tested. Oblique non-round land rotation deferred. |
| [M2 footprint artwork](generic-library.md#package-artwork--2026-12-16), [Altium](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint), Dec 16 | Linux X11 Power IO copy saved a 6 × 3.5 mm housing offset +1 mm. Tests verify clipped connector silk and a round polarized body through ECO, board rotation, save/reopen and assembly SVG. Removing mechanical paths left Gerber and drill samples identical. Removing legend changed silk only. | Components → Pin header → Footprint Wizard → Package body. Silk gap 5 mm blocked placement, 0.2 restored it. Body X → review → Place → click → Esc → Save All. Browser recovery also tested. Inline extension. Context and keyboard alternatives unverified. Courtyard DRC deferred. |
| [M3a guided patterns](generic-library.md#guided-patterns), [Altium standard wizard](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint), Dec 16 | Linux X11, disposable Power IO. Saved [ten-pin header](../verification/0.4.0/guided-header.png) with 12.70 × 5.08 mm housing. Native checks cover every offered family default, measured override, DIP-14 corners, SIP end, passive spacing, terminal body, three independent SMD dimensions and TSSOP reopen. Chromium checked geometry and artwork for all ten. MCP previewed terminal preset. | Components → generic part → Footprint Wizard → Pattern. Header Columns 5, Rows 2 → review → Place → click → Esc → Save All. Previewed socket, terminal at 5.08 mm with 8.2 mm depth, axial, positive radial and all five IC patterns. Edit as arrays and Esc exercised. Inline adaptation, standalone Tools and context routes remain open. No live Altium comparison. |
| [Named preset compatibility](generic-library.md#named-preset-compatibility--2026-12-16), [Altium Footprint Wizard](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint), Dec 16 | Linux X11 Power IO copy. RC3 placed Row2, executed ECO and saved. Reopened with the consolidated engine. Design → Update PCB reported synchronization. Six native file hashes unchanged after cancel. Tests compare all 61 stock definitions and recipes with RC3 and reopen independent Row6 and custom six-pin bindings. | Components → Pin header → Footprint Wizard → Pattern → Pin header → Columns 24 → Enter. Preview showed 24 contacts and 60.96 mm body. Esc discarded the draft. Inline entry unchanged. Standalone library context route deferred. |
| Grouped offline atlas · Copperfold extension, Dec 16 | Linux Chromium. The web view shows 21 footprint cards. The unfiltered 20-page print view still contains 61 land diagrams. All native presets and guided geometry checks pass. | Footprints → Pin headers and sockets → Row12 → Customize showed 12 pads. Back to catalog, symbol link to Row4, search for Row16 and direct Row16 fragment tested. No Altium equivalent. |

## Connected port and component drag · 2026-12-16

Linux X11 under Xvfb with software Vulkan. [Connected drag](connected-drag.md#first-fixed-node) and [ADR 0036](../adr/0036-schematic-lead-routing.md) define the local routing rule. Reviewed Altium's [schematic preferences](https://www.altium.com/documentation/altium-designer/preferences/schematic) and [wire editing](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity) on 2026-12-16. No live Altium comparison.

| Check | Evidence |
| --- | --- |
| Design result | Disposable hierarchical board copy. Two fragmented leads each became one three-segment orthogonal wire. Five port drags and two component drags preserved the complete compiled pin map, clean ERC and empty ECO. After undoing the two component moves, save and reopen retained exact port positions and wire geometry. Engine tests in `connected_drag` cover both wire directions, alignment, undo, branch and crossing protection, fixed labels, explicit junctions, color boundaries, disabled joining, a shared terminal and rejection of a short. |
| Interaction | Opened the child sheet from Projects, zoomed with Page Up, dragged each port body and the attached component with the primary mouse button, and released to commit. Observed the connected right-angle routes. Ctrl+Z and Ctrl+Y restored the previous and subsequent paths. Ctrl+S cleared the dirty state. MCP placement of both existing ports used the same routing engine. Menu and context-menu alternatives, cancellation and other platforms were not exercised in this check. |

### Portable KiCad model import · 2026-12-17

| Acceptance check | Linux evidence | Remaining differences |
| --- | --- | --- |
| Design result | Dual round trip kept model bytes, transform and datasheet URL after deleting the source model. A moved private diagnostic board with three drill process tags changed for testing reopened with 139 model assignments matching all 16 source files byte for byte. All 69 other components lacked model references. The unchanged board was rejected for mixed drilling on one span. | No mixed-span manufacturing claim. Repeated channels share library geometry. |
| Interaction | CLI project import, moved-project MCP document read and mechanical inspection exercised. Uses [Altium Embed Model](https://www.altium.com/documentation/altium-designer/pcb/3d-bodies) semantics (consulted 2026-12-17) automatically on conversion. | Desktop import, alternate gestures and platform-specific model discovery outside Linux unverified for this change. |

### I1 · Mixed drill processes · 2026-12-17

- Design result on Linux. Mixed Dual saved and reopened both processes. Unmodified private input succeeded with three 0.100 mm hits in micro-L1-L2, 191 mechanical vias, zero DRC findings and validated CAM. Supersedes the mixed-span rejection above.
- Interaction. Tested CLI import, reopen and output. See [Altium separate drill output](https://www.altium.com/documentation/altium-designer/pcb/blind-buried-micro-vias), consulted 2026-12-17. Stack editor creation of mixed processes and alternate desktop entries unverified.

### I2 · Electrical review · 2026-12-17

- Linux design result. Dual regression checks 0.15 mm internal clearance for D1 alone and an exclusion in stored policy notes. The private original has two bidirectional entries paired to two input ports, causing four endpoint findings. Both source declarations survive.
- Interaction. CLI import and ERC. [Altium KiCad import](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import), consulted 2026-12-17. Diagnostic text and conservative exclusion handling are local choices. Interactive cross-probing unverified.

### I3 · Drawing and placement transfer · 2026-12-17

- Linux design result. Dual round trip checks text rotation, position, room scope and group mapping including a via. Library regression checks filled silk and its stroke. Private fixture retained placement outlines without five artificial placement violations.
- Interaction. CLI import and native round trip tested. Desktop group controls and technical preview unverified. [Altium import](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import) consulted 2026-12-17. Room enforcement and group expansion are Copperfold mappings.

### I4 · Project-owned component data · 2026-12-17

- Linux design result. Dual round trip verified manufacturer, Sim.Pins, datasheet URL, binary PDF and SPICE bytes after removing local sources. The private example had nine Sim.Pins mappings and 36 populated datasheet properties across logical physical-part definitions.
- Interaction. CLI project import and MCP readback verified. [Altium parameters](https://www.altium.com/documentation/altium-designer/schematic/parameters) consulted 2026-12-17. Imported parameter display is read-only. Saving a PDF from the desktop remains unverified.

### I5 · Private two-layer import acceptance · 2026-12-17

- **Design result, Linux.** Repeated CLI conversion of unchanged KiCad source, native save, relocation, source-copy removal and reopen. All 160 connectivity groups, 208 placements, 1,181 tracks and 194 vias matched. Confirmed empty ECO, zero DRC, four explained ERC endpoints and validated export. Independently parsed both nine-layer plot sets and matched all 284 plated operations including five slots and three laser hits, five nonplated holes, all source track strokes and copper, mask and paste flash centers within 0.001 mm. Five additional top strokes trace the explicit 0.010 mm boundary of a custom pad. Native thermal relief and plane refill differ, especially near the connector. Glyphs and clipping differ. Exclusions are evidence only. Repeated channels use shared library definitions. Unlinked mounting-hole construction circles, reference placeholders, arbitrary groups and plot preferences are not fully reproduced. The Dual test also verifies a deliberately deficient via ring, independent hole minima and mixed-span lamination.
- **Interaction, Linux.** Opened an isolated native copy and double-clicked a repeated child sheet, PCB and power sheet in Projects. Observed five channel tabs and five placement rooms. Selected a capacitor and opened Properties → Imported parameters. Manufacturer, order code, description and datasheet citation were visible. [Altium import](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import), [parameters](https://www.altium.com/documentation/altium-designer/schematic/parameters) and [drill output](https://www.altium.com/documentation/altium-designer/pcb/blind-buried-micro-vias) consulted 2026-12-17. CLI conversion was used for the comparison. Import Wizard, keyboard shortcuts, context entry, cancellation, via process label, PDF save and other platforms unverified in this pass.

### V17 · Portable dependencies and I1–I5 · Linux X11 · 2026-12-22

[Public sources and acceptance checks](retro-v17-portability.md) · [Measured results and limits](../verification/retro-v17-portability.md).

| Task | Design result | Interaction |
| --- | --- | --- |
| Portable models | Reopened embedded STEP. Matched both sides at four rotations in XY. | Import Wizard, Projects, View → 3D Layout Mode, 3 and Shift+Z. |
| I1 | Two processes on L1–L2, separate drill ownership. | Select Object → Via → Properties identified both processes. |
| I2 | Exactly two reports for the Right mismatch. Left unaffected. | Validate and double-click both ends. Correct entry in Properties, revalidate, Undo, Redo, reopen. |
| I3 | One outside member D1 after strict rule, undone cleanly. Missing group UUID reported. | MCP board_tools. Desktop group recovery unverified. |
| I4 | Different shared fields fail before publication. Moved PDF byte match. | Wizard Back and reanalysis, Finish, Imported parameters, cancel, write failure and retry. |
| I5 | Compared mixed processes, slots and NPTH. Exchanged hits and 2 µm shift refused. | CLI plus independent parsing. Silk parsed only. |

### V18 · Older and current generic terminals · Linux X11 · 2026-12-22

[Contract and dated AD references](retro-v18-terminals.md) · [Evidence](../verification/retro-v18-terminals.md) · [ADR 0146](../adr/0146-stock-terminals.md)

| Check | Observed | Limits |
| --- | --- | --- |
| Design | Six siblings, 24 distinct named nets matched 24 lands with empty follow-up ECO. Mixed library retained twelve wires and six symbols. STEP and colored IEC regressions passed. | Imported mark removal and recovery tested. Native directive creation DC-066. |
| Interaction | P P, tile Place, Project Components drag, Space, X/Y, Tab, repeat, right-click and Esc. Wired placement and Properties mode change persisted. Checked PDF and Atlas. | Tile drag did not place. See U07 for other placement paths. Per-pin controls DC-252. |

### V19 · Local archive walkthrough · Linux X11 · 2026-12-22

[Contract and dated references](retro-v19-exit.md) · [Package evidence](../verification/retro-v19-exit.md)

| Check | Observed | Limits |
| --- | --- | --- |
| Design | Four correct pairs routed and reopened with clean ERC, DRC and ECO. Receiver project unchanged. Parsed Power IO plots and drill. | No native Windows or macOS run. |
| Interaction | Two-tab Split Vertical, J3.1 cross-probe, 3D orbit, Output Job, both sheets, stack, All, preflight, Esc, Apply, Undo, Redo, batch DRC. | Tagged 0.10.0 opens setup directly. Current preview requires explicit application. |

## Physical packages · 2026-12-17

P1 covers radial electrolytic capacitors. Public references reviewed 2026-12-17 include Altium's [footprint creation](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint) and [placement rules](https://www.altium.com/documentation/altium-designer/pcb-placement-rules). Copperfold exposes this through generic component configuration. The presets and comparison controls are local decisions documented in [ADR 0063](../adr/0063-physical-package-recipes.md).

| Check | Linux evidence | Remaining limits |
| --- | --- | --- |
| Design result | On disposable Bus Demo copies, placed a 470 µF, 25 V capacitor and reopened it with the selected case, drawing reference and source confirmation intact. Engine tests at 11 mm centers with a 16 mm height limit distinguished tall and wide substitutes, flagged a lower voltage rating and preserved pad identity on a body change. Checked ECO isolation, drill and silk output records, save/reopen and conflicting regeneration. MCP smoke exercised preview, placement, edit and persistence. Five v0.5.0 example copies retained binary document hashes and empty ECOs after save. | Conservative body screening, no independent CAM inspection or manufacturer certification. No automatic reconstruction of recipes for imported geometry. |
| Desktop interaction | Linux Xvfb, Components → search electro → Polarized electrolytic capacitor → Radial package from dimensions. Exercised preset selection, mm/mil, source entry, comparison, click placement, Esc, Save All and Properties → Configure Generic. Applied a wider case, undid and redid it during development. On the final build, cancelled a 12.5 mm draft with Esc and reopened the editor at the original 10 mm diameter. Headless Chromium exercised three Atlas cases and height and spacing controls. | Alternate menu, context and shortcut paths, Windows, macOS and direct Altium interaction unverified. |

Formatting, locked workspace build and tests (538 passed, 19 ignored), all-target Clippy with warnings denied, MCP smoke and Atlas verification passed.

### P1B · Additional physical packages · 2026-12-17

Public [Altium footprint creation](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint) reviewed 2026-12-17. The inline form, example dimensions, terminal conventions and substitution screening are [Copperfold decisions](parametric-packaging.md). Linux verification follows.

| Check | Observed | Limits |
| --- | --- | --- |
| Design result | A disposable ten-part fixture transferred axial R and D, film C, chip R and C, a terminal block, DIP, SOIC and two QFNs through ECO. Native reopen reproduced each footprint and yielded an empty ECO. Tested incorrect dimensions, terminal contacts distinct from copper, asymmetric offset, cumulative pitch tolerance, incompatible substitutions and read-only comparison. A rotated QFN16 + EP exported 16 perimeter openings and four 0.45 mm square center flashes without a full center flash. | Internal Gerber command inspection only. No independent CAM, supplier drawing or IPC certification. |
| Interaction | Linux Xvfb, Components → search QFN → Generic QFN IC → Package from dimensions → QFN-32 + EP. Inspected preview, comparison warnings, Place, sheet click, Esc, Save All and reopened Properties. Configure Generic blocked Apply for a change to QFN-16 + EP. Verified corrected package label and three-pole terminal block selection and placement. MCP previews exercised each group. Headless Chromium switched all 13 additional Atlas examples and checked height feedback, alongside the existing radial comparison and 62 stock patterns. | Other families tested through the shared engine and preview, individual desktop paths unverified. Alternate menu, context, default shortcut, Windows, macOS and direct Altium comparison unverified. |
| KiCad | Disposable import tests for saved board land patterns, project-owned models and stacked pads with process windows passed. The importer retains geometry and process data where supported. | No Copperfold recipe inferred from KiCad geometry. Imported dimensions do not supply drawing provenance or tolerances. |

Workspace formatting, locked build, tests (544 passed, 19 ignored), all-target Clippy with warnings denied, MCP smoke and Atlas verification passed.

### P2 calculated surface lands

2026-12-18 · Linux. Reviewed [Altium's IPC footprint wizard](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint). Copperfold offers [these calculations](parametric-packaging.md#calculated-surface-lands--p2) in the generic component editor. Public references and independent examples establish a limited estimate. No IPC certification or live Altium parity assessment.

| Acceptance check | Observed | Remaining limits |
| --- | --- | --- |
| Design result | Six independent chip and SOIC examples matched spans, gaps, land sizes and courtyard bounds. Tested process tolerances, missing limits, invalid overrides, manual recovery and frozen variants. On a disposable two-part fixture, exported top copper and paste retained 0.836 × 0.924 mm chip lands until ECO execution, then used 1.036 × 1.024 mm. The SOIC retained 1.620 × 0.593 mm lands. | Inspected generated aperture commands. No independent CAM or assembly test. Additional termination geometries need their own worked examples. |
| Interaction | Xvfb on a disposable Bus Demo project. Components → Resistor → Package from dimensions → Chip 0603 · calculated. Changed density, selected override, switched to Least, restored calculated dimensions, clicked Place and sheet, Esc and Save All. Reopened Properties showed C · Least. Searched 555, selected calculated SOIC, changed fabrication to 0.05 mm and observed recalculated dimensions. Placed and reopened a nominal SOIC with override status visible. MCP and Chromium Atlas checks covered all six density previews. | Inline controls replace the separate PCB library wizard. Alternate menu, context and shortcut paths, Windows and macOS unverified. |
| KiCad | Existing disposable project and library import tests passed. Preserve explicit lands and process windows. | No Copperfold density, tolerance or override policy inferred from imported pad geometry. |

Locked workspace build, formatting, all-target Clippy with warnings denied, workspace tests (548 passed, 19 ignored), MCP smoke and Atlas checks passed.

### P3 generated package bodies

Linux, 2026-12-18 · [Altium footprint wizard](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint) and [3D bodies](https://www.altium.com/documentation/altium-designer/pcb/3d-bodies). [Scope and deviations](parametric-packaging.md#generated-package-bodies--p3).

- **Design result.** Generic tests checked ten package variants for unchanged lands, closed shells, positive volume and STEP round trips. A bottom-side three-pin terminal block rotated 90° with 0.75 mm standoff survived ECO and native reopen with housing Z −12.85 to −2.35 mm. Tested linked STEP precedence, value edit, restoration and custom copy. MCP exercised SOIC export and radial placement/edit. KiCad CLI 10.0.6 independently read nine generated models on a disposable board and exported all 55 expected solids without the board body. Imported KiCad model references retain the existing asset workflow. No parametric recipe is inferred from a mesh. Existing disposable import tests passed.
- **Interaction.** Linux X11/Xvfb, disposable Bus Demo. Components → Resistor → Package from dimensions → Axial → Produce 3D / STEP model. Scrolled over preview, dragged to rotate, compared 2D, ISO and Front with pad markers, placed R1 by click, Esc, Save All, reopened and inspected Configure Generic. The 3D preview retained the case and leads. Standalone export tested through the engine and MCP. Native file chooser, PCB panel export gesture, alternate menu/context and shortcut paths, Windows, macOS and live Altium comparison unverified.

Formatting, locked workspace build, all-target Clippy with warnings denied, workspace tests (551 passed, 19 ignored), MCP smoke and Atlas checks passed.

### P4 project footprint batches

Linux, 2026-12-18 · [Altium PCB Libraries](https://www.altium.com/documentation/altium-designer/components-libraries/file-based-libraries/pcb) · [Scope and CSV format](parametric-packaging.md#footprints-batch-generator--p4)

- **Design result.** All eleven native templates yielded fifteen footprints matching single-package generation, with unchanged schematic and PCB. Native save/reopen preserved the library. Repeating the same batch reused all fifteen. A placed capacitor reused its generated footprint. Tests exercised undo, quoted CSV, duplicate rows, invalid dimensions, conflicting names and atomic rejection. MCP previewed and generated a mixed four-output batch and confirmed reuse. The Atlas exposes the same templates. Existing disposable KiCad import tests passed. No new PCB primitive or KiCad batch metadata is involved.
- **Interaction.** Linux X11/Xvfb, disposable Bus Demo copy. Tools → Footprints Batch Generator → Add template → chip calculated → Preview → Generate → Save All. Reopened and verified all three densities showed reuse with Generate disabled. Duplicated a row and entered a nonzero surface tail. Preview highlighted the invalid row and prevented generation. Corrected Below face to zero, generated three 3D variants alongside the three originals, used toolbar Undo, Redo and Save All. Reopened and previewed both sets again with no new variants. Tested Escape. Native file pickers, alternate menu and keyboard entry, other platforms and live Altium comparison remain unverified. Separate library destinations, Excel and drag/drop remain open.

Formatting, locked build, Clippy with warnings denied, locked workspace tests (553 passed, 19 ignored), MCP and Chromium Atlas checks passed.

### P5–P6 and P8 · Part Choices and ActiveBOM

Linux X11/Xvfb 2026-12-18 · [Public references and differences](component-management.md).

- **Design result.** Power IO tests cover competing manufacturers, failed low-voltage approval, revision invalidation, withdrawal, undo, stock, MOQ, price, currency, native reopen and consolidated output. No board or schematic change from sourcing. Project-owned supplier observations are snapshots.
- **Interaction.** On a disposable Power IO copy used Project → ActiveBOM, selected C1, entered an example manufacturer and source, checked the pin and fit controls, saved, observed Awaiting approval, approved separately, verified the MPN and missing quote warning, escaped and saved. Native export picker, networked supplier results and alternate entries unverified. No live reference comparison. Windows and macOS untested.

### P7 · Portable generic design revisions

Linux X11/Xvfb 2026-12-18 · [Component acquisition and revision references](component-management.md) and [local contract](component-management.md#p7--portable-generic-revisions).

- **Design result.** Tests transferred a capacitor between independent native projects. The destination retained its candidate, omitted the project link, price and approval, reopened offline, and accepted only the direct successor for the taller can. A modified file and an old revision were rejected. MCP captured, compared and applied a 470 µF revision on a disposable Power IO copy.
- **Interaction.** Used Components → Component revisions, entered a temporary library folder, clicked Refresh and opened the resulting file. Inspected revision 1, drawing reference, size and candidate. Clicked Place, clicked the schematic to create C4, pressed Esc and used Save All. The red placeholder required local review. Native file pickers, alternate keys and desktop revision update unverified. Custom and vendor library migration remains open.

### P9 · Datasheet-assisted generic configuration

Linux X11/Xvfb 2026-12-18 · [Acquisition reference and Copperfold extension](component-management.md#p9--drawing-evidence).

- **Design result.** Tested tolerance expansion, outward rounding of mil limits, unconfirmed provenance, retained fields, ordering invalidation and malformed rows. Equivalent chip measurements preserve pad geometry while creating fresh recipe IDs. MCP mapped a height tolerance on a disposable project and checked source metadata.
- **Interaction.** Reopened disposable Power IO with the P7 capacitor. Selected C4 → Properties → Configure Generic → Review datasheet dimensions. Entered fixture source and drawing, previewed height = 14 mm, inspected retained fields, used the draft and verified the Local source and 14.00 height. Applied and saved. No live Altium comparison, remote PDF acquisition, Windows or macOS test.

### P10 · Integrated component workflow and local preview

Linux x86-64, 2026-12-18 · [Reference audit and acceptance procedure](component-management.md).

- **Design result.** A 470 µF can with mapped height limits survived revision transfer and native save/reopen with measurement evidence intact. Saving an unplaced successor retained reusable candidates. Project-only links, supplier offers, fit checks and approval did not transfer. Local approval selected the part. A taller successor removed that selection and left the PCB untouched. MCP placed the mapped proposal and exercised package change, approval, CSV, revision use and reopening on a disposable project.
- **Interaction.** The Power IO desktop checks above exercised sourcing, revision browsing, placement, reopening and drawing review in separate passes. The full transfer and successor rejection were automated at engine level. Native file dialogs, alternate entries, live supplier services, Windows and macOS remain unverified in this run.
- **Local package.** Locked debug and release builds, formatting, all-target Clippy with warnings denied and workspace tests passed (558 passed, 19 ignored). MCP smoke covered 164 advertised tools with selected workflows. Chromium matched 62 presets and ten guided packages. Gerbonara parsed both Power IO variants with 19 plated holes each and only top paste differing. The 0.6.0-p10 Linux archive passed five demo checks and the bundled ngspice AC sweep. No publication.

### P11

Linux x86-64 · 2026-12-18 · 0.6.0 development build · [Altium references, differences and procedure](component-management.md#p11) · [Engine fixtures](../../crates/eda-engine/tests/library_updates.rs) · [Desktop regression](../../apps/copperfold/src/desktop/ui/library_updates.rs) · [MCP](../../scripts/smoke_mcp.py).

| Task | Design result | Desktop interaction and recovery |
| --- | --- | --- |
| P11A / CMP-004 | Power IO copy with C4 r1 and a local height edit showed a missing revision with no source, then an edited successor with both files. Bulk selection skipped it. Engine tests distinguish duplicate files, missing revisions and conflicting successors. | Opened Tools → Update From Libraries on a schematic. Entered a folder, pressed Enter, clicked Select unmodified updates, then individually checked C4. Confirmed its local edit warning and kept value. Native folder picker unverified. |
| P11B / CMP-005 | Relay pitch changed from 5.00 to 5.08 mm. Side-by-side pad centers showed ±2.500 and ±7.500 changing to ±2.540 and ±7.620 mm with unchanged drills. Capacitor review showed changed height, unknown ratings and sourcing effects. | Clicked Review Changes, scrolled both previews together, used Back and Esc to discard a proposed parent update. Library previews are independently scaled. Legacy symbols without artwork show pin positions. STEP and simulation content comparisons remain partial. |
| P11C / CMP-006 | Disposable relay project initially exposed only the active sheet in the UI. Corrected both dialogs to use the full project. After Save All and restart, parent K1 was still r1. Driver K2 and K2_Second were current at r2. Separate engine check updated two logical designs across sheets while preserving one local value and an excluded instance. | From Sheet1 selected both rows, unchecked K1 and reviewed both affected references on Driver without changing tabs. Applied once. Verified the dialog retained usable height after closing and reopening. A shared definition updates all its physical occurrences. |
| P11D / CMP-007 | After minimizing pin travel, changing Power IO C1 from vertical to a horizontal library capacitor rotated it 90°, refitted two wires and raised the expected generic review finding. Applied and undid. Separate C4 replacement reopened at 330 µF. On routed Catalog Power IO, duplicate destinations failed atomically. Reversed R1 pin mapping retained the mapped positions, named nets and drawing IDs on reopen. | Right-clicked the component body → Replace Component, chose a linked project symbol, edited value and reviewed assignments and ERC before applying. Tested Ctrl+Z. Properties shortcut, manually changing every dropdown and other Altium entry points remain unverified. Single-part visible pins only. |
| P11E / CMP-003 | ActiveBOM showed one old relay and two updated ones. Two footprint ECO rows affected four pads each, zero routes. Both executed. Engine tests verified empty follow-up ECO for the relay and routed resistor cases. MCP validated successor scan, preview, apply, loss of obsolete approval in CSV and a mapped replacement. | Used receipt buttons to inspect ActiveBOM and PCB ECO in separate passes. After reopening the relay project used Design → Update PCB Document, Validate Changes and Execute Changes. Two done, zero pending or skipped. Separate Power IO preview showed 25 pre-existing ECO rows before and after update. |

Two project-owned fixtures split the acceptance example between a repeated relay package and a routed resistor with explicit pin reversal. No obsolete routed relay, live provider, Windows, macOS or licensed Altium comparison was exercised. No dedicated shortcut or other alternate path is claimed. See the [release audit](../verification/0.6.0-p11.md).

### R2–R3 · Net constraints · 2026-12-18

- Design result on Linux. Disposable routed Power IO, top IO_IN minimum 250 → 360 µm, Apply PCB Rules, Save All, reopen via CLI. Exactly two DRC_TRACK_WIDTH results at 98425 against 141732 native units, attributed to Net override 1. Engine physical tests cover class inheritance, exclusions and stronger opposing clearance. A disposable four-layer KiCad import retained the VCC exclusion on reopen and reported an unmatched exclusion.
- Interaction on Linux Xvfb. Used Design → Constraint Manager → Physical by Net, clicked the minimum cell, typed 360 and pressed Enter. Scoped replaced Inherited on IO_IN. Apply exposed Undo Edit physical constraints. Right-click reset is covered at the edit-helper level only. Alternate entry and OS paths remain unverified. [Public references, date and limitations](physical-rules.md#physical-by-net--070).

### R4 · Connection Matrix · 2026-12-18

- Linux disposable Power IO. Changed passive/passive to Warning, saved and reopened through CLI. Seven net-specific ERC_PIN_CONFLICT warnings. Integration tests cover all default pin orders, independent overrides, reset, multiple roots, drawing anchors, hidden pins, supply scope and duplicate identifiers.
- Linux Xvfb. Project → Project Options → Connection Matrix, left-click the passive diagonal, close and Save All. Undo Set ERC mode became available. Reset tested via engine only. Port cells, context entry and other platforms remain unverified. [Reference and behavior](rules.md#070-schematic-validation).

### R5–R8 · Additional board checks · 2026-12-18

- [Public references and scope](rules.md#optional-board-checks--r5r8). Linux Power IO routed copy, Design → Constraint Manager → Clearance & Escape. Enabled all three checks, entered a deliberately restrictive 179° minimum, applied, saved and reopened via CLI. The first pass reported 59 angles. Excluding coincident rays removed two false corners. Reopened MCP review returned 57 angles, one unassigned pin and both previous width findings. There is no stack plane on this fixture. Alternate entries, direct placement-side UI and native Windows/macOS unverified.
- Linux planning tests compare online, batch and preview at a 45° branch, including equality and a different layer. A four-layer fixture measures 5080 µm along a bent plane connection, fails at 5079 and reports a missing via. Placement restriction and unassigned-pad settings survive reopen. Disposable four-layer KiCad import preserved a singleton angle minimum and reported unsupported overlapping rules without widening. MCP schema checked for the new settings.

### R9 · Violation review · 2026-12-18

- Linux Xvfb disposable routed Power IO. Tools → Design Rule Check, Run, filter width, select first, Waive Violation, enter reason and Return, Hide waived, Save All. Two width results became one visible result, raw total stayed 62 and the manifest contained one waiver. The checker identified the missing stack plane.
- Engine tests cover raw evidence, changed measurement, stale revision, blank reason, save/reopen, revocation and undo. Context menu, Escape and non-Linux interactions unverified. [Public source and exact matching limits](rules.md#drc-review-and-waivers--r9).

### R10 · Source width transfer · 2026-12-18

- Linux routed Power IO copy. [Source widths and ECO](physical-rules.md#source-widths-and-eco--r10). Applied preferred 0.40 mm, then maximum 0.50 mm to IO_IN. The saved PCB reopened with top width limits 141732, 157480 and 196850 native units in eda.pcb_resolve_rules. Only the minimum came from Net override 1. Tests cover removing the source maximum, partial ECO dependencies and rejecting 0.5 mm routes outside explicit bounds by 1 µm. At equality both preview and commit passed.
- Linux Xvfb. Design → Constraint Manager → Source Rules, select IO_IN, switch from Minimum to Preferred to Maximum without losing selection, type 0.5, Set Net Width. Applied stayed empty until transfer. Save Source Rules, close, Design → Update PCB Document, check the named net and maximum, Validate Changes, Execute Changes. Pass and Done, zero pending. Close, Save All. Use Inherited Width verified through the engine only. No alternate entry or other OS verified.

### R12–R13 · 2026-12-18

- Linux Xvfb, routed Power IO copy. Design → Constraint Manager → Physical Rules → Minimum Clearance Matrix. The first + click collapsed the panel. Fixed unstable panel identity and retested +, click, Ctrl+A, 5000, Enter for Track/Pad under IO_IN top, Apply PCB Rules and Save All. Reopened stdio confirmed track_pad 5000 and 49 clearance findings. Right-click reset and alternate routes unverified.
- [Scope and references](physical-rules.md#r12r13-object-spacing). On Linux the planning suite confirms symmetric object order, opposing-net filtering, preview, widened region search and exact native spacing. A disposable KiCad copy transferred 420 µm Pad/Via through reopen and reported Via/Text for review.

### R13–R16 · 2026-12-18

Public references and bounds in [validation controls](rules.md#r14r16-validation-controls) and [physical rules](physical-rules.md#r12r13-object-spacing). Linux Xvfb with software rendering on a separate routed Power IO copy.

- **R13** · The engine regression for extended pads checks an isolated filled footprint polygon, adds a touching bridge to the land, then moves the bridge to the opposite layer. Only continuous same-layer copper extends the connection and selection. Polygon association alone cannot establish contact. Arbitrary stroke combinations and visual selection of the synthetic case remain unverified.
- **R14 and R16** · Design → Constraint Manager → Clearance & Escape, click both process checkboxes. Routing Topology → LED_A → Daisy Simple, enable Maximum stub length and enter 1000. Apply PCB Rules and Save All. Fresh stdio reopen confirmed both flags, 1000 µm and zero DRC. Engine tests separately exercised collapsed openings, paste contact, clipped arms and repour, excessive branches, dissimilar via spans and split parallel exposure.
- **R15** · Project → Project Options → Error Reporting showed all three additions at Error. Close and use Project → Validate PCB Project. Status showed zero ERC and four omitted. Bus, sheet and multipart faults verified in engine tests. Desktop repair of seeded defects, alternate keys and context entries and other operating systems remain unverified.
- **Transfer** · [KiCad PCB reference](https://docs.kicad.org/9.0/en/pcbnew/pcbnew.html) reviewed 2026-12-18. Preserve imported zone thermal gap, bridge width and process offsets where supported. Do not infer Copperfold process checks or daisy limits from geometry. No new mapping of minimum resolved spokes or custom topology policies. The disposable completed Rev A comparison retained the same four sheet-interface findings and zero DRC and ECO rows. That control does not exercise the optional policies.

### S2–S4 · 2026-12-18

[Public interaction references](../plans/0.8.0.md) and [scope](schematic-reuse.md). Linux Xvfb, disposable routed Power IO. Select TP4, Ctrl+R, click twice, Escape. Two TP? copies appeared. Tools → Annotation → Annotate Schematics, start 50, Down then across, reset all unlocked. Preview showed 19 changes. Accept produced TP50 and TP51. Three Ctrl+Z operations restored the original 17 components. The annotation test covers package locks and undo. Duplicate menu, alternate input paths and other operating systems unverified.

Select +5V wire → Edit → Select → Physical Connection selected ten objects. Drag the selected horizontal wire up and save. Fresh CLI reopen found zero ERC findings and zero ECO rows. The connected_drag suite separately exercises a four-way connection with a crossing and remote same-name label, movement and undo. This local selection extension has no verified Altium shortcut.

### S5–S6 · 2026-12-18

[References](../plans/0.8.0.md) · [Channel paths](schematic-reuse.md#s5s6--channel-paths). Linux Xvfb, generated disposable controller. Double-click IO.edasch in Projects, select BankB_Zone4. Editor and eight physical tabs visible. U2_BankB_Zone4 and TP4_BankB_Zone4 visible. Long physical names crowd the narrow drawing. The first fixture exposed ten off-sheet findings. Repositioned banks and connected supply stubs. The revised eight-way automated test checks clean source ERC, shared rails, distinct physical IDs, synchronized port edits, BOM, retained tracks and empty ECO after reopen. The sibling apply button, alternate menu paths, other OSes and equivalent Altium behavior have not been directly exercised.

### S7 · 2026-12-18

[Reference and differences](schematic-reuse.md#s7--signal-harnesses). Linux Xvfb. On a disposable revised controller copy, Place → Harness → Signal Harness, accept SPI1 and SPI defaults, click two points, Esc twice, Save All. Blue trunk with compact SPI1 and SPI caption, one transaction. Fresh ERC empty. The buses suite separately exercises four unrelated nets across two sheets, native round trip, empty ECO and incompatible declarations breaking the link. Context entry and cross-sheet wiring by mouse unverified.

### S8 · 2026-12-18

[Public snippet workflow](../plans/0.8.0.md) · [Portable scope](schematic-reuse.md#s8--local-snippets). Linux Xvfb. Select Power IO R1, Edit → Design Reuse, name resistor and Save Selection. Close the source, open a different empty project, select resistor, Place Snippet and click the sheet. Save All. Fresh CLI ERC identified R? and its expected open pins. Engine test removes destination libraries first, checks footprint pin bindings, reuse, conflicts, undo and independent reopen. Panel menu, right-click entry and other platforms unverified.

### S9 · 2026-12-18

[Sheet presentation and sources](schematic-reuse.md#s9--sheet-presentation). Linux Xvfb, disposable Other project from S8. Place → Drawing Tools → Rectangle, click opposing corners around R?, Place → Text String, type Bias, select Bold and Place, click within the box, Save All, exit and reopen. Both marks visible after restart. Routed Power IO regression exercises three shapes, rotated text, zero-length rejection, independent native reopen, identical connectivity and ERC, empty ECO and undo. Page template unit test verifies destination identity after JSON round trip. Native file chooser, alternate menu, redraw, edit and cancellation interactions unverified.

### S10 · 2026-12-18

[Controller](../../crates/eda-engine/tests/support/controller.rs) · [Sequence and references](../plans/0.8.0.md). Linux Xvfb, fresh generated project. Open Interfaces.edasch. J101–J102 carry D0 through D3 and J103–J104 carry MOSI, MISO, SCLK and CS on SPI1. Design → Update PCB Document, Validate Changes, Execute Changes. All 42 changes completed, zero pending or skipped. Close, Save All, exit. Fresh CLI reopen showed no ERC findings or ECO rows. The new footprints await placement and routing outside the original Power IO outline. This is an editing test. The connector pairs are independent of the eight driver channels. No functional controller, electrical suitability or production readiness claim.

The hierarchical_sheet test checks the eight paths, shared supplies, eight independent interface nets, connected drags of both trunks after ECO, propagation of a revised driver to all eight BOM references, stable tracks and empty ECO after reopening. The separate MCP smoke exercised portable copy/paste, sheet graphics, signal harness placement and undo. Visible Linux session smoke passed. Other desktop operating systems, alternate gesture paths and live comparison remain unverified.

Disposable private Rev A KiCad import repeated the earlier comparison with 160 matching groups, empty ECO and DRC, four known USB direction findings and the five 10 µm custom-pad outline strokes. Gerbonara matched 284 plated operations and five nonplated holes. No source files or native user projects changed.

## Technical documentation

Linux, 2026-12-19. [D1–D11 reference links and dates](../plans/0.9.0.md) · [Print and Draftsman contract](technical-documentation.md) · [Engine tests](../../crates/eda-engine/tests/publishing.rs) · [Independent PDF checks](../../scripts/verify_prints.py). Desktop observations used an isolated X11 display and a disposable routed Power IO copy. The interaction evidence covers Copperfold against the public instructions only.

| Task | Design check | Interaction check and open differences |
| --- | --- | --- |
| DOC-001/002 · direct print | Poppler and Pillow checked a four-page Channel Demo, searchable text, 200 × 160 mm first page, bookmarks and link records. A 254 dpi render placed Power IO at 50 × 30 mm and matched the reflected image. | Ctrl+P opened schematic preview. Switched to PCB and toggled mirror. File menu, native PDF chooser, following links in a reader, physical queue, Windows and macOS unverified. |
| DOC-003 · reuse | Template round trip removed author, custom values, stamp and device anchors. A balloon blocked export until rebound. | Tools save and load dialogs unverified. Local layouts only. |
| DOC-004 · dimension | Changed a drill from 2.540 to 3.810 mm, refreshed, removed it and confirmed a broken reference blocked generation. Measured 50 and 30 mm dimensions in exported Power IO. | Opened Draftsman from print workspace. Selected Horizontal from the list, clicked Pick feature and the highlighted top-left corner. Properties changed from BL to TL. New document menu, project context menu and right-click cancellation unverified. |
| DOC-005 · refresh and save | After an MCP board translation, stale revision and stale source each blocked publication. Explicit refresh regenerated all three pages. Engine job undo and failed-package cleanup passed. | Dragged an assembly note on paper, enabled drawing output, applied, closed and used Save All. Reopened from Documentation by double-click and read three pages via CLI. Tools refresh after an actual ECO unverified. |
| DOC-006 · schedules | Template views and tables produced PDFs. A fresh disposable Rev A KiCad import saved and reopened with matching source stamps. MCP generated five schematic pages, one PCB page and six drawing pages after splitting dense tables. | Verified the standard drill and layer table preview. Manual table placement, visual inspection of every dense row and vendor acceptance unverified. |

DOC-001–006 · Linux 2026-12-19 · [Print reference and scheduling contract](technical-documentation.md#background-rendering). On a disposable Rev A import, Ctrl+P showed rendering progress on page 1. Checked USB Connector and the driver sheet and clicked Next before completion. Page 2 of 3 showed progress, then USB Connector. Switched to Draftsman and selected page 6 while rendering. Tests compare lazy pages with full export in both natural and custom order and reject obsolete results. Physical printing remains unverified.

### Window consistency

Linux, 2026-12-19 · [Public sources and window policy](design-environment.md#window-policy). On a disposable Power IO copy, Ctrl+P opened the large dialog. Changed the job inclusion box and clicked the title close control. Keep editing retained the change. Escape prompted again and Discard left the project clean. Reports → Board Information showed 50 × 30 mm in the shared review dialog. Its title close control returned to the PCB. Design → Layer Stack Manager remained a floating tool with two copper layers. The desktop smoke test saved and reopened with clean routed DRC. Construction tests guard the shared entry points and width limits. Other individual dialogs, alternate entry points, multiple monitors and other platforms have not been retested.

DOC-001/002 · 2026-12-19 Linux · [Print range and preview reference](technical-documentation.md#background-rendering). On a fresh disposable Rev A import, Ctrl+P showed all five pages checked. Clicking USB Connector previewed page 2 without changing the five-page range. Clearing its separate checkbox retained its preview, marked it excluded and changed the count to four. The selection test preserves custom job ordering while browsing. The public screenshot establishes distinct navigation and range controls. The named list is a Copperfold addition.

DOC-001–006 · 2026-12-19 · [Native workspace reference](design-environment.md#window-policy). Linux X11 on a disposable Rev A import. Observed separate application and preview window IDs. Moved the child to (345, 90), resized to 920 × 670 and opened the driver sheet in Projects while the child stayed open. Browsed the third sheet, selected Pages From and discarded the range edit. Reopening Ctrl+P from the driver sheet showed page 3 of 5. After changing inclusion, native window-manager close requests to child and owner each retained both windows and prompted to discard. Keep editing retained the draft. Discard closed only the child. The original files were untouched. Physical monitor transfer, mixed DPI, Windows and macOS remain unverified.

**Native window identity · Linux KDE Wayland, 2026-12-19.** The [shared window host](../../apps/copperfold/src/desktop/surface.rs) sets the Copperfold application ID and embedded icon on both the root and detached workspaces. In an isolated KWin session with a Power IO copy, Ctrl+P previously produced a generic yellow W and no child application ID. After rebuilding, the Wayland trace showed both windows setting `Copperfold` and both title bars displayed the copper C. This is a desktop integration fix. System-owned chooser windows and other platforms were not checked.

DOC-001 · 2026-12-19 · [Printed Data, General tab](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/printed-data) documents printer choice and copies. Linux X11, disposable routed Power IO. Print… opened a modal with asynchronous discovery. Both local CUPS printers appeared, neither was preselected because the system has no default. Escape retained preview without submitting. Reopened, chose a queue and clicked Print. A substitute lp process captured the destination, one copy, scaling disabled and a single 200 × 160 mm PDF verified by Poppler. Physical output, OS-specific printer settings and other platforms remain unverified.

### Draftsman document and print separation

2026-12-19 · Linux X11, isolated desktop, disposable Power IO routed copy. [Chapter audit and source links](../plans/draftsman-audit.md) · [Desktop regression tests](../../apps/copperfold/src/desktop/ui/publishing/draftsman.rs). This supersedes the combined workspace, Apply to Job for drawings and second printer confirmation described in earlier observations.

| Workflow | Design check | Documented interaction check |
|---|---|---|
| DOC-003/004 · Source document | Opened an existing three-page drawing. Added a blank drawing with an assembly view. Ctrl+S and fresh process restart preserved both drawings and their different contents. Automated checks also cover invalid title, removal and save scope. | File → New → Draftsman Document → [Default] → OK opened an A4 tab. Double-click under Source Documents reopened it. Properties displayed the sheet and item. Project context creation and template file chooser unverified after the split. Save and discard are shared with the job. |
| DOC-004–006 · Edit sheets and views | Inserting after sheet one moved Assembly to sheet three. Undo returned to three sheets and Redo restored four. Added a second page to the other drawing via context menu, placed another assembly view and saw it on page two in Print. Automated insertion check covers inherited portrait paper. | Exercised Tools → Add New Sheet, Ctrl+Z/Y, page right-click → Add New Sheet, toolbar Place → Board Assembly View, left click, Ctrl+wheel, right-drag, Ctrl+PgDn and Ctrl+S. Main Place menu inspected. Context placement, Enter, refresh after ECO and feature picking unverified in the new tab. |
| DOC-001/002 · Print | An isolated replacement for lp captured a PDF for pages 3–4 while excluded page two was visible. Poppler confirmed two A4 pages beginning with Assembly. Automated test checks saved mirror setting cannot affect direct print. No paper printed. | Ctrl+P opened separate previews for drawing, schematic and PCB. File → Print on a drawing opened at page two. Chose an explicit queue, Pages From, browsed another page and clicked Print once. Saw submission response. Cancel and Escape returned to the editor. Real drivers, Windows, macOS, PDF chooser and job setup after the split unverified. |

### Draftsman conformance retest

2026-12-19 · Linux X11 · 2deb885 · [Public source inventory and decisions](../plans/draftsman-audit.md#capability-decisions) · [Tutorial and lifecycle report](../verification/0.9.0-draftsman.md). These findings supersede any broader inference from earlier successful preview, job or save checks.

| Workflow | Design result | Interaction and recovery |
|---|---|---|
| DOC-003/007/008/016 | Blank A4 opened and changed to ANSI B size. Eleven items reopened from shared job storage. | T01–T05, T13. Project context creation passed. Save As, sheet template and server save unavailable. Used Save and Ctrl+F4. Independent discard remains open. |
| DOC-004/011 | Serialized three TL/TR widths and three TL leaders. PDF contained three 50.000 labels and three Bounds TL labels. Profile accepted an invisible target. | T10–T11 and F1/F3 failed. Three reference clicks created separate objects. Right-click stopped placement. Multi-source callout unavailable. |
| DOC-005/009/010 | Top assembly and both fabrication faces exported at 2:1. Isometric rendered and was deleted. | T05–T08. Main menu and numerical scale worked. Front and isometric scale missing. Desktop ECO and full parent refresh unverified. |
| DOC-006/012 | Two stack rows and 17 BOM items rendered. Bottom drill openings, slot distinction and note bounds failed independent checks. | T09/T12/T14 and F2/F4. Retried stack placement after rendering. Row limit allowed a subset. Slot and overflow cases were engine probes, not desktop interaction checks. |
| DOC-001/002/013–015 | Prior print checks remain scoped to their fixtures. No drawing DXF, free graphics or other project type result established. | PDF job checkbox and CLI export exercised. Driver, interactive container routing and missing tool paths remain unverified or deferred in the inventory. |

### Draftsman corrections

2026-12-19 · Linux X11 · [Published tutorial, substitutions and independent review](../verification/0.9.0-draftsman.md#corrected-candidate) · [Public references](../plans/draftsman-audit.md). Supersedes the corresponding failures at 2deb885.

| Workflow | Design result on a routed Power IO copy | Interaction and recovery |
|---|---|---|
| DOC-004/011 | Correct assembly ID despite fabrication first. One 30 mm height and 50 mm width. J1 and J2 point at BOM items 7 and 8. Invalid targets block PDF. | Main menu edge pairs, location, repeated placement, Escape, source highlighting, mismatched item feedback, right-click and undo exercised. Same-item additions engine only. Context menu and Enter unverified. |
| DOC-006/012 | Slot hits reconcile to G85. No false bottom holes. Expanded text and full schedules checked at publication. | Placed BOM and stack in editor. Inspected saved PDF. Subset and continuation controls tested through engine only. Dense drill label collisions remain possible. |
| DOC-003/007–010/016 | Ten objects reopened and exported. Template destination collision preserved bytes. | Project context, page size, scale, pan, fit, Delete, Ctrl+S and Ctrl+F4 exercised. Template collision tested below chooser. Save As, page templates, isometric controls and parent links remain open. |

**DOC-004 · Selection, 2026-12-19, Linux X11.** [Public reference and behavior](technical-documentation.md#dimension-selection). On a disposable routed Power IO assembly, selected a vertical dimension by its main stroke, extension and tick. Blank space in the former 28 × 7 mm rectangle selected the underlying view. Created a 2.540 mm J2 dimension, selected the short vertical stroke, dragged its tightly framed text below the pads and selected it again by an extension. Verified 2.540 in the exported PDF after save and reopen. J2's origin coincides with one pad and the picker chose the origin for that endpoint. Individual reference-handle dragging remains open. Automated tests cover rotated and horizontal bounds, balloon, center mark and finite line distance.

**DOC-008/009 · Navigation and board selection, 2026-12-19, Linux X11.** [Public sources and selection policy](technical-documentation.md#drawing-view-selection-and-zoom). On a disposable Power IO drawing, clicked inside the assembly at 2:1 and switched to Fit. The blue box followed the board in each case. The 140 × 100 mm layout frame stayed unchanged. Held the wheel over J2 and dragged upward from 1× to 2.543×, then down to 1×. J2 stayed near the press point, the view remained selected and the document revision and print scale were unchanged during zoom. Automated geometry check covers Fit, 1:1 and 2:1. Ctrl+right drag and other platforms unverified.

**DOC-004 · Live extension lines, 2026-12-19, Linux X11.** [Reference and expected movement](technical-documentation.md#live-linear-dimension-movement). On a disposable routed Power IO copy at 3.97×, held the J2 2.540 mm text and dragged diagonally. The number, line and ticks moved with both extensions ending at the original points. No old dimension remained. Escape restored the initial location without a revision. Repeated and released, observed the same position after refresh and saved. Only the position changed in the saved annotation. Fresh CLI export retained 2.540, 30.000 and 50.000 mm. [Regression](../../crates/eda-engine/tests/publishing.rs) compares horizontal, vertical and aligned preview strokes with output geometry on both sides and back at the start. Horizontal and aligned pointer drags and non-Linux platforms remain unverified.

**DOC-004/008 · Same-sheet refresh, 2026-12-19, Linux X11.** [Behavior and source](technical-documentation.md#same-sheet-refresh). On a disposable Power IO drawing, dragged the J2 2.540 mm dimension, released, then repeated twice in rapid succession. The dimension remained selectable at its updated position while the footer indicated a pending refresh. No blank sheet in 140 sampled frames of the first run or 139 samples of the consecutive moves. The [renderer test](../../apps/copperfold/src/desktop/ui/publishing/rendering.rs) holds a worker pending, checks two updates to label bounds and strokes against the retained texture, then verifies that a changed static view stays distinct and an uncached second sheet never displays the old one. Other platforms unverified.

**DOC-004 · [Dimension grid](technical-documentation.md#dimension-grid), Linux X11 2026-12-19.** On a disposable Power IO drawing used G to set 5 mm, toggled Shift+E twice, chose Place → Linear Dimension, picked two features and clicked off-grid. Esc ended repeat placement. Ctrl+S stored (80,45) mm. Dragging text and saving stored (90,35) with both anchor IDs unchanged. Publishing regression covers horizontal and vertical alignment, hidden/disabled grid, old drawing defaults and persistence. View and Properties paths unverified. General guide snapping and keyboard nudges remain open.

**PRJ-001 · [Document renaming](session.md#document-renaming), Linux X11 2026-12-19.** Disposable routed Power IO. Right-clicked the open schematic in Source Documents, chose Rename, typed main and pressed Enter. Tree, tab and disk changed together. Esc on the next attempt retained main.edasch. Reopened and used History & Version Control → Rename on the PCB to create board.edapcb. Git showed old path deleted, new path added and manifest modified. Renamed the embedded drawing to plan, opened it and saved with Ctrl+S. Engine tests cover dirty child hierarchy, unchanged compiled connectivity after reopen, collisions, undo/redo and a scoped Git commit with R100 and unrelated staging intact. OK button, Windows, macOS and case-insensitive volumes unverified.

**DOC-004 · [Anchored zoom](technical-documentation.md#drawing-view-selection-and-zoom), Linux X11 2026-12-19.** On a disposable Power IO drawing a 170 px middle-button drag from Fit to 3.106× moved a vertical stroke another 5 px right after the gesture. With scroll inertia suspended only on frames applying a zoom offset, the same 890 × 490 px drawing region was pixel-identical while held, immediately after release and at two later samples over 1.5 seconds. Right-drag still panned. The egui regression checks the next 60 frames. Ctrl+right drag shares this path but was not retested here.

**DOC-009 · [View titles](technical-documentation.md#view-titles), 2026-12-19 Linux X11.** On a Power IO copy, dragged the Left-Above assembly title below the PCB, saved with Ctrl+S, inspected Manual offset (65,110) from the unchanged (55,35) frame on a 5 mm grid. Publishing tests cover six presets, manual movement, serialization, scale and side changes, custom text/font, visibility and PDF output. Property toggles and Esc during drag unverified interactively.

**DOC-009 · [Assembly captions](technical-documentation.md#assembly-component-captions), Linux X11 2026-12-19.** Power IO copy. At 3.84×, Ctrl-dragged U2 and rotated with Space. Saved Manual offset changed from (−3,−5) to (−18,−10) mm on a 5 mm grid, rotation from 90° to 180°. Esc canceled a subsequent move. Ctrl+Z/Y restored both states. Deliberately overlapped R1 and D2, exercised View → Select Overlapped, saved and reopened, then used Shift+Tab and Ctrl-drag to extract R1 while D2 stayed put. Publishing tests compare native reopen, PDF and editor label bounds, source PCB equality, independent views, reference rename, templates, caption presets and silkscreen position. Shift-click group edits, BOM and source-position controls unverified interactively. No commercial session comparison.

**DOC-004/008 · [Undo and redo redraw](technical-documentation.md#same-sheet-refresh), 2026-12-19 Linux X11.** Dragged an assembly view title on a disposable Power IO sheet, pressed Ctrl+Z then Ctrl+Y. Sampling a 600 × 420 px interior region at 60 fps found 18 dark frames per command before the fix and zero in 150 frames after it. Redo restored the relocated title. The desktop session regression exercises repeated undo/redo while a replacement is pending and checks sheet insertion undo. Toolbar entry unverified in this check.

**DOC-004/008 · Moving a dimensioned view, Linux X11, 2026-12-19.** [Reference and interpretation](technical-documentation.md#moving-a-dimensioned-view).

- Design result. A disposable Power IO assembly moved from (55, 35) to (75, 50) mm. Horizontal and vertical annotations moved from (145, 145) and (75, 100) to (165, 160) and (95, 115). Saved coordinates and reopened drawing agreed. Engine regression checks rendered strokes and text bounds including an aligned dimension and leader, plus isolation of a second view and a sheet note.
- Interaction. Opened the drawing from Projects, dragged inside the board and released. Verified the resulting outline and dimensions, Ctrl+Z, Ctrl+Y, Escape during another drag and Ctrl+S. The board image refreshes after release. Numeric Position uses the same operation but was not separately exercised in the UI. No alternate menu or context entry verified.

### Draftsman D12–D17

**DOC-007 · Linux X11, 2026-12-19.** [Reference and scope](technical-documentation.md#independent-pcb-drawings). On a disposable Power IO copy opened the embedded drawing, moved the assembly, used Projects → drawing context → Save As, entered assembly and pressed Enter. Verified the tab, project path and independent assembly.edadwf. The two-document regression checks saving one dirty drawing, discarding the other, refusal of an occupied destination, Save As preserving the initial file and Rename maintaining the reference. Reopen revealed UUID sorting could change tab and print order. Added explicit manifest order. Local History restore, linked discard via close dialog and alternate menu routes remain unverified.

**DOC-008 · Linux X11, 2026-12-19.** [Editing](https://www.altium.com/documentation/altium-designer/draftsman/placement-editing-techniques) and [keys](https://www.altium.com/documentation/altium-designer/shortcut-keys/draftsman-editor). Power IO sheet marquee selected three objects. Right moved all by one 5 mm grid interval. Tested Edit → Paste after Ctrl+C and Tools → Add New Sheet. Empty system clipboard initially prevented Ctrl+V. After providing a text description for native clipboard events, retested Ctrl+A, Ctrl+C, Add New Sheet, Ctrl+V, Ctrl+S. Three saved sheets have distinct view IDs with both dimensions pointing to the corresponding view. Engine-independent editor test rejects a lone dimension on another sheet. Shift-click, object frame snapping, alignment, cut, duplicate and context alternatives not separately exercised. Transformations of graphical primitives follow under DOC-013.

**DOC-004 · Linux X11, 2026-12-19.** [Altium dimension placement](https://www.altium.com/documentation/altium-designer/draftsman/dimensioning-tolerances). On Power IO used Place → Linear Dimension, picked the assembly top edge off center and clicked above the board. Saved TR and TL and checked the 50 mm result. Place → Angular Dimension, top edge, right edge and text outside the upper right corner produced a 90° sector. Esc exited repeat placement. Engine test covers parallel rejection. Circular copper rim picking, property reattachment, context placement and nonrectangular boards still need visual acceptance. Free reference points, arbitrary PCB arcs and center-mark angular targets are deferred to D19.

**DOC-013 · Linux X11, 2026-12-20.** [Scope and commands](technical-documentation.md#drawing-graphics). Power IO, main Place → Graphics, rectangle, circle, arc, triangular solid region. Checked live outline, right-click completion and Esc. Saved, restarted, reopened. Esc cancelled a corner drag without revision change. Repeating to completion resized the rectangle independently of the enclosed circle. Engine gallery exercises all six kinds, rotation and mirror round trips, JSON, preview, PDF and an embedded Copperfold icon image. Image chooser, line placement, alternative menus and platform-specific interaction remain unverified.

**DOC-004a · Linux X11, 2026-12-20.** [Properties and defaults](technical-documentation.md#dimension-styles). Selected the new upper measurement on Power IO, opened Properties → Dimension style, enabled dual units, entered precision 2 and symmetric tolerance 0.1 mm. Confirmed updated label and saved fields. Engine regression checks bilateral 50.00 +0.254/−0.127 mm and 1.97 +0.010/−0.005 in, offset and PDF after an edit. Limits, reset and shortcuts to Properties not separately exercised.

**DOC-010 · Linux X11, 2026-12-20.** [Reference and limits](technical-documentation.md#linked-detail-and-section-views). Power IO, main Place → Additional Views. Picked assembly cut, side and frame. Picked circular detail center, radius and frame. Moved assembly and inspected linked markers. Reopened, dragged the detail marker and nudged the parent right one 5 mm grid interval. Saved coordinates confirmed both dimensions moved 5 mm and neither expansion moved. On a second assembly used Space before the first click to place a horizontal cut. Poppler showed both cuts and a 4:1 detail on their intended sheets. Engine tests cover broken parent, restoration, asymmetric board growth and publication bounds. Rectangular, drill and fabrication crops, resize, deletion recovery and alternate menus await desktop checks.

**DOC-005 · Linux X11, 2026-12-20.** [Update workflow](technical-documentation.md#linked-detail-and-section-views). On disposable Power IO changed R1 to R17 in schematic Properties. Design → Update PCB Document → Validate Changes → Execute Changes showed a passing completed row. Saved, returned to the drawing and observed the stale-source warning. Direct drawing PDF failed. Right-click sheet → Import Changes From PCB, save and regenerate succeeded. Closed Copperfold and exported the saved output job by CLI. Checked R17, three pages in manifest order, two cuts, linked detail, 50.00 ±0.100 mm and inch equivalent, and drawing revision 24 in the package manifest. This ECO retained identities. Removal and reattachment through a second desktop ECO, Tools entry, printer and other platforms remain unverified.

### Draftsman D18 and D19

**DOC-002a, 003a, 012a · Linux X11, 2026-12-20.** [References and commands](technical-documentation.md#sheet-templates-and-drawing-output-profiles). On disposable Power IO, opened OutJob, configured separate output, entered fab, chose A3 Fit, previewed sheet two, applied and saved. CLI package contained Drawings-fab-01.pdf, Poppler confirmed A3. Reopened and used Properties to hide the title block, save a sheet template, load on another page and apply to all. Checked all three saved flags and 9/5/4 objects. Ctrl+P still used A4, toggled grid and region, cancelled. The system chooser did not appear on the isolated display. Retested with a typed path. Automated checks cover publication of only the second drawing, manifest revisions, invalid names, clipping and BOM expansion/contraction. Desktop reflow, physical printing, menu alternatives, Windows and macOS unverified. See [acceptance scope](../plans/draftsman-audit.md#d18-and-d19-acceptance-plan-2026-12-20).

**DOC-004a, 011a · Linux X11, 2026-12-20.** [Reference and constraints](technical-documentation.md#drafting-annotations-and-navigation). Disposable Power IO, Place → Annotations. Placed datum A at the right edge and a position frame on J3. Empty tolerance prevented output. Entered 0.2 mm and datum A, saved and reopened. Explicitly rebound the pre-fix letter-only reference after the identity check changed. Verified selection encloses just the frame. Added a finish near one end of the same edge, inspected 83.66% in Properties, entered Ra 1.6 and checked the PDF. Set open arrows and four secondary places for the upper dimension and copied to document defaults. Reopened output showed 50.00 ±0.100 mm [1.9685 ±0.004 in]. Synthetic annotations exercise UI behavior only. The engine rejects a replaced datum with the same letter and checks reference repair and movement. Not checked visually on alternate placement paths, mirrored boards or every symbol.

**DOC-008 · Linux X11, 2026-12-20.** [Editing](technical-documentation.md#drafting-annotations-and-navigation). Filtered Bookmarks by detail, selected the result and moved its sheet down. Checked Sheet 1, Sheet 2, Sheet 3 after save and output. Selected an assembly caption, Edit → Format Painter, clicked detail and assembly titles then Escape. Both saved explicit font overrides. Ctrl+C on a circle, Edit → Paste at Cursor, Escape, repeat, click, Ctrl+Z restored the original count. Copied the circle to a new blank Draftsman tab via Ctrl+V and Ctrl+S. On restart the two files contained distinct IDs and identical 30 mm diameters. OutJob produced separate three-page and single-page A3 PDFs. Formatting shortcuts, multi-selection format paste, keyboard placement and non-Linux paths unverified.

**DOC-014 · Linux X11, 2026-12-20.** [Reference and subset](technical-documentation.md#dxf-drawing-graphics). File → Export Graphics to DXF via typed filename. Independent ezdxf 1.4.5 read mm, two closed lightweight polylines, circle and arc with zero audit errors or fixes. File → Import from DXF into another sheet selected four editable shapes. Saved and reopened. Engine round trip checks geometry and rectangular recognition, rejects unsupported entities and nonzero polyline widths atomically. Native browse, third-party authoring tools, alternate units and text placement still need visual checks.

### W10 · MFG-001a/b · 2026-12-20

[Public Output Job references and behavior](output-containers.md) · [M2 checks](../verification/0.10.0-m2.md). Linux X11 routed Power IO copy. Result — independent folder membership, explicit unchecked status, persistence and matching CLI/MCP/desktop sets. Interaction — Projects, job editor, setup, reorder, undo, context and F9 tested. Multiple logical jobs share a document. Unlisted entry paths and other platforms unverified.

### W10 · MFG-002a/b · 2026-12-20

[Public fabrication references, tutorial and exclusions](plot-drill-setup.md) · [M3 evidence](../verification/0.10.0-m3.md). Linux X11. Result — registered direct and job exports on routed Power IO, independent two- and four-layer decoding and malformed input checks. KiCad auxiliary origin and plot preferences reported for manual setup. Interaction — blank job through Select Used, NC setup, links and F9, context, Edit, Alt+Enter, Ctrl+Z/Y, direct X2 and NC, Esc, occupied destination failure and recovery, reopen. Classic and X2 share one generator. Direct settings are per-user. Other platforms and unlisted controls unverified. M8 retains composed drawing reconciliation, 0.16.0 advanced plot profiles.

### IO-001 · CM5 IO Board component interoperability · 2026-12-20

Linux X11 · [Altium references and derived wizard journey](cm5-import.md) · [design and interaction results](../verification/cm5-import.md). Unlisted gestures and other platforms unverified. Partial until whole-project qualification.

- [C1](cm5-c1.md) · J11. File → Import Wizard, preview, cancel, finish, PCB reopen. NPTH, mask, through-pad stencil and slot outputs checked separately. Arbitrary mask stacks deferred to 0.13.0.
- [C2](cm5-c2.md) · Module1. File → Import Wizard, review, cancel, repeat and finish. Local clearance checked separately from drilled size and mask. Native package lengths, repeated STEP placements and export verified on disposable examples. Explicit missing-model notice on the public board. Multiple distinct assets and per-body editing deferred to 0.13.0.
- [C3](cm5-c3.md) · H1–H8. Reviewed wizard exclusions and cancel, selected schematic and PCB parents after finish. Checked NPTH, both masks, no assembly rows and no additional film changes. Rectangular courtyard extents may select corners outside the circle. Curved placement and exact collision deferred to 0.13.0.
- [C4](cm5-c4.md) · J10 and J22. Both notices reviewed before wizard cancel, then Finish and Components → Preview models. Two distinct retained technical layers and unchanged decoded manufacturing outputs. Board mechanical color, visibility, creation, layer mapping and output selection deferred to 0.13.0.
- [C5](cm5-c5.md) · J4. Wizard and Components → Import Library Part → Import from File, preview, import, undo, PCB drag and Properties rotation. Decoded both overlay films. Native fixed text moves with the footprint. Full text editing, adjustable readability and font matching deferred to 0.13.0.
- IO-001 at C5, superseded by C6 below. All 78 linked parts of CM5 IO Board revision 2 acquired individually into a single disposable library and matched after reopen. The unmodified project stops on a channel name with punctuation. A diagnostic copy also exposed separate units of Module1 on different sheets. [Altium Component Part](https://docs.developer.altium.com/cdm/classes/des_ComponentPart/) 2026-12-20. Track both hierarchy gaps for 0.13.0. No board, plotting or unlinked logo qualification implied.

### IO-001.C6 · KiCad hierarchy and package identity · 2026-12-20

- **Design result** · [C6 contract and public references](cm5-c6.md), [evidence](../verification/cm5-import.md). CM5 IO Board revision 2 schematic-only import on Linux, reopened native state after ECO matches KiCad XML for all 210 pin groups, 68 BOM identities and 78 placements. Explicit NCs, notes and polylines retained. Empty repeat ECO. Check ERC differences before use.
- **Interaction** · File → Import Wizard → Schematics only, preview, cancel, repeat, finish and double-click Projects child documents, including the punctuation-bearing GPIO sheet. Dual repeated channel selection exercised. Tools hierarchy, Ctrl+click and context jumps unverified. Line style fidelity, deeper hierarchies and arbitrary component type editing remain IO-001 0.13.0. Linked board conversion follows in C7.

### IO-001.C7 · Curved board and mapped copper · 2026-12-20

- **Design result** · [C7 and public references](cm5-c7.md), [independent checks](../verification/cm5-import.md). Four-layer CM5 IO Board converted on Linux, 78 linked placements, 160 matching connected groups, empty ECO. Reviewed class membership and effective spacing, each track, arc and via, and independent drill and film data. Repour initially introduced a split at J4 on M2_3v3. C8 tracks physical continuity. No fabrication approval.
- **Interaction** · File → Import Wizard, both designs, progress, scroll to exterior F.Cu note, Cancel without writes, repeat and Finish. Projects → PCB1, inspect board and change active layer. Rounded Dual imported, moved D2, undid and saved. Alternate entry paths and a live reference comparison unverified. [Altium tracks and arcs](https://www.altium.com/documentation/altium-designer/pcb/tracks-arcs) checked 2026-12-20. Unfilled solid overlay rectangles use line primitives. Rectangle editing, dimension and alignment-target transfer, exact glyphs, arc editing and tuning handles remain IO-001 0.13.0.

### IO-001.C8 · Imported thermal reliefs · 2026-12-20

- **Design result** · [C8 and public references](cm5-c8.md), [independent checks](../verification/cm5-import.md). On Linux a fresh CM5 conversion and native reopen retained 160 connected groups, no ECO and no opens after regenerating copper. Independent plots show distinct 0.30 mm end spokes on six J4 lands. Ten clearance findings remain. Dual reconnected on repour and a shortened pour correctly isolated two pads. Earlier imports need a new conversion. Partial lateral ties and early island pruning remain IO-001 0.13.0 differences.
- **Interaction** · On an isolated Linux desktop, File → Import Wizard → Next on Dual, cancel and confirm no writes, repeat and finish. Double-click PCB1 in Projects, Tools → Polygon Pours → Repour All, check status and Polygon Manager. Drag D2, see airwire, Ctrl+Z/Y/Z, Ctrl+S, reopen and inspect plotted copper. Opened converted CM5, switched from root schematic to PCB1 and verified Repour All reported 218 islands. Context alternatives, repour selected and live Altium comparison unverified. [Altium signal-layer polygons](https://www.altium.com/documentation/altium-designer/pcb/signal-layer-polygons) checked 2026-12-20.

### Project open · schematic before PCB repour · 2026-12-20

- **Design result** · Linux X11 software rendering, disposable [CM5 IO Board](../verification/external-boards.md) copy on a warm filesystem. Before the change the first window appeared after about 15.1 s debug and 2.1 s release. Standalone debug measurement gave 0.13 s to read native data and 14.3 s for 218 pour islands. Updated first schematic visible at 0.74 s debug and 0.35 s release, with release board visible at 2.43 s from launch when immediately requested. Single local samples including screen polling, no startup guarantee. Native reopen still matches 210 pin groups. Worker tests reject changed board and library data, reuse valid fill and reuse visible ownership. Power IO desktop and MCP smoke exercised save and reopen.
- **Interaction** · [Open workflow](ui.md#opening-larger-projects--2026-12-20), [Altium project access](https://www.altium.com/documentation/altium-designer/opening-projects-documents) checked 2026-12-20. Launched with missing project, saw path error and recovered through Recent Projects to Power IO. File → Recent Projects → CM5 displayed the opening indicator. Direct CM5 launch, double-click PCB1 while pending, see progress and change tabs back to schematic, open HighSpeed in Projects and return to the completed PCB. The spinner and staging are Copperfold choices. Native picker, alternate shortcuts, interrupted-save dialog, live concurrent edits, other platforms and live Altium behavior unverified in this check.

### W10 · MFG-005a · 2026-12-20

- **Design result** · [IPC-2581 A review profile](intelligent-exchange.md), [checks](../verification/0.10.0-m4.md). Linux disposable routed Power IO. Desktop, CLI and MCP agreed byte for byte. Independent validation covered the XML schema, 17 placements, seven nets, copper and 19 drill hits. A revised and reopened copy exported in inches. Original precision loss, stale revision, occupied file and imported Dual stack rejected. ODB++, revision B, job integration and vendor qualification outstanding.
- **Interaction** · [Altium fabrication data](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/fabrication-data) checked 2026-12-20. Linux X11 PCB → File → Fabrication Outputs → IPC-2581, Esc, Browse and cancel, precision error and correction, OK, inspect path and coincident-hit warning, retry with new name. Alternate entries, generated document tree, live Altium and other platforms unverified.

### W10 · MFG-005b · 2026-12-20

- **Design result** · [CAM scope](cam-inspection.md) and [record](../verification/0.10.0-m5.md). Linux, exported Gerber and drill files only. Disposable Power IO, 36 registration grids, classic four-layer and fresh reopened KiCad Dual. Independent Gerbonara comparison across 558 files. X2 placed logical inner 2 at L2, classic required confirmation. Both shifted drill controls reported two endpoints. Missing M02 rejected. Endpoint registration cannot certify annular ring, clearance or connectivity.
- **Interaction** · [Altium CAM verification](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/cam/imported-data-verification) and [analysis](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/cam/document-analyzing) checked 2026-12-20. Linux X11 File → New → CAM Document, File → Import → Quick Load, process report, Tables → Layers, Layers Order, Layers Sets. Corrected order, applied and reopened. Shift+M with Snap on J1 produced 2.54 mm and 0.1 inch, Esc, Q, cycle overlapping candidates and isolate top copper via layer context menu. Locate shifted hit, recover from failed load, append two Gerbers and reject duplicate. Alternate menus, native browse, other platforms and live Altium unverified.

### W10 · MFG-003a, MFG-006a, MFG-001b · 2026-12-20

- **Design result** · [M6 scope](assembly-publication.md), [review](../verification/0.10.0-m6.md). Linux disposable routed Power IO. R1 changed from P1 to P2 only in alt. D2 shown with zero purchase quantity, absent from 16 placements. All 16 board origins, centers, pin 1 locations, rotations and sides compared against neutral fixture data after reopening. CSV and tab data agreed, direct mil matched metric. Per-row override produced variant BOM with base placements. Separate Fabrication job retained unchanged Gerbers and drills. Invalid physical mapping rejected. Repeated-sheet alternatives remain restricted.
- **Interaction** · [Altium variants](https://www.altium.com/documentation/altium-designer/variants-in-design), [assembly](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/assembly-data) and [tutorial](https://www.altium.com/documentation/altium-designer/tutorial/output-documentation-project-release) checked 2026-12-20. Linux X11 Project → Variants, Part Choice, Differences Only and Not Fitted. Added Assembly job, BOM and Pick and Place. Double-click, cancel, Alt+Enter, Configure, metric, link, Ctrl+S, close tab, reopen, F9. PCB File → Assembly Outputs and Reports → Bill of Materials, variant selection and generate. ActiveBOM row filtering and selection checked on split groups. Alternate context entries, other OS and live Altium unverified.

### W10 · MFG-003b and MFG-005b · 2026-12-20

- **Design result** · [Electrical verification](electrical-verification.md) and [independent checks](../verification/0.10.0-m7.md). Linux disposable Power IO native reopen, Gerbonara, Shapely and neutral pin map. Seven top fabrication assignments, six assembly bottom, LED_A uncovered. 35 pad identities plus eight vias, seven named groups plus isolated U2.1. Separate edits of exported films produced open, short and both together. Missing reference sites never establish full coverage. Two-foil positive artwork profile only. Imported Dual four-layer films gave no comparison.
- **Interaction** · [Testpoint Manager](https://www.altium.com/documentation/altium-designer/pcb/adding-testpoints), [CAM verification](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/cam/imported-data-verification) and [comparison](https://www.altium.com/documentation/knowledge-base/altium-designer/generate-ipc-d-356a-document-and-compare-to-extracted-netlist) checked 2026-12-20. Linux X11 Tools → Testpoint Manager, listed and single-net assignments, Locate, Ctrl+Z/Y/S, both File menu reports and filter. CAM Quick Load, Analysis → PCB Design Check/Fix prompt cancel/retry, Tools → Netlist → Extract and Compare, Shift+N, Esc, Locate, Q, missing reference and File → Import → Netlist recovery. Other platforms, alternate context paths and live Altium unverified.

### W10 · MFG-001b/c, MFG-002b, DOC-002 · 2026-12-20

- **Design result** · [Drawing publication](manufacturing-drawings.md) and [evidence](../verification/0.10.0-m8.md). Linux, disposable Power IO alternate and imported Dual. Poppler confirmed separate and combined sheets, drill sizes, slot lengths, face, stack and population. Desktop, CLI and MCP agreed on seven pages. Both stale revision and stale source blocked generation.
- **Interaction** · [Output Jobs](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs), [Printed Data](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/printed-data). Projects, Add PDF, Report Manager cancel, Add New Documentation Output, All Draftsman Documents, Enabled, Ctrl+Shift+O, numbered links, double-click, Alt+Enter, F5, Save and F9 exercised. Direct print via Ctrl+P and File menu, PDF export only. Other alternate paths unverified unless recorded. No system printing, Smart PDF, printer profiles or licensed comparison.

### W10 · MFG-004a · 2026-12-20

- **Design result** · [Local release](local-release-flow.md) and [qualification record](../verification/0.10.0-m9.md). Linux Power IO. Two jobs with Fabrication DRC and metric assembly data. Matched folder, ZIP and reopened output on disposable inputs. Staged content changes, stale revision, missing Git membership and assigned failures blocked. Unchecked validation labeled. Base and alternate D2 and R1 populations independently compared.
- **Interaction** · [Local stages](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/design-release/local), [PostProcess](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/postprocess-outputs). Project menu and project context, source Details, assign, prepare, Stop, cancel with decline and discard, inspect, pack, report, folder and ZIP bypass and Copy Files after reopen. Explore tested with a recorder. External viewer, physical printer, non-Linux shortcuts, alternate paths outside the record and Workspace workflows unverified.

### W10 · M10 qualification · MFG-001 through MFG-006, IO-001 · 2026-12-20

- **Design result** · [Qualification](manufacturing-qualification.md), [external results](../verification/0.10.0-m10.md). Linux, fresh Rev A and CM5 electrical imports matched source multi-pin partitions and NC hit sets. CM5 failed assigned release DRC. Full vendor geometry remains blocked in IO-001. Both external CAM extractions incomplete.
- **Interaction** · [Local release](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/design-release/local), Linux X11. Project menu, Prepare on damaged tutorial, VIN12 diagnostic, replaced damaged copy, edited Copy Files from Projects, Save All, Prepare, Review Data and Publish Folder. Verified second file in both sets and reopened only Sources. See matching M2–9 entries for earlier checks. Other platforms and live Altium unverified.

[Owned fixture checks](../verification/0.10.0-qualification.md) use independent parsers, corrupted copies and revision controls. These checks do not qualify an external board for fabrication.

### M11 · LAY-005, W10 and IO-001 · 2026-12-20

- **Design result** · [Chapter audit](../verification/0.10.0-audit.md) and [fresh evidence](../verification/0.10.0-m11.md). Linux, [26.11 AdvancedPour](https://www.altium.com/documentation/altium-designer/new) pad and via probe failed to establish Direct or Relief contacts between hatch lines. No Connect control remained isolated. 0.11.0 gap. M10 repeated, CM5 validation refused as expected. Prior Linux download preserved all unedited design files after a job edit.
- **Interaction** · [Project access](https://www.altium.com/documentation/altium-designer/opening-projects-documents), [Output Jobs](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs). Linux X11 recovered from missing path via Recent Projects. Projects double-click, Ctrl+Z/Y/S, F9 group diagnosis, Configure → IPC-D-356A, save and generate verified. Hatch probe exercised engine and CLI only. Other platforms, picker and alternate entries unverified.

**Open chapter gaps** · [SCH-016](../parity/schematic-editor.md) needs project-wide numbering and separately numbered compiled sheets in print. [RUL-004/007](../parity/design-rules.md) cannot request a second, lower-priority rule set for forced batch validation. [COL-005–007](../parity/collaboration.md) defer hosted system exchange, process assignments and concurrent collaborator controls. See [dated references and scope](../verification/0.10.0-audit.md). These are inspection results. Desktop interactions unverified.

### W10 · M12 packaged handoff · 2026-12-20

- **Design result** · [Linux evidence](../verification/0.10.0-m12.md). Optimized extracted binary retained electrical job edit, blocked broken board, recovered and produced reviewed 17- and 22-member local ZIPs on disposable Power IO copies. Regenerated the latter from only Sources. Independent film, drill, placement and drawing checks passed.
- **Interaction** · [Local release](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/design-release/local). Linux X11. Projects right-click and Project menu, configuration, Save All, F9, validation diagnosis, Prepare, review, View, Pack Data and report. See evidence for distinct paths. Alternate shortcuts, remote publication and native Windows/macOS unverified.

## W01 · Local starter retrospective · 2026-12-20

[Creation sources and required branches](retro-01-create.md) · [R01a evidence](../verification/retro-01-create.md). Linux X11.

- Result. Created two native starters, reopened both with clean ERC, DRC and empty ECO. Dirty save and retry, occupied destinations and foreign-file preservation have regression coverage.
- Interaction. Startup New Project and both File → New → Project entries, folder picker and cancellation, path preview, invalid-name and collision recovery, Create, Projects and Recent Projects exercised. No local-root AD shortcut established. Windows and macOS unverified. Empty projects, parameters, default paths, template selection and constraint mode remain required under PRJ-001.

## W01 · Local options and design parameters · 2026-12-21

[Public sources and contract](retro-01-options.md) · [paired results](../verification/retro-01-options.md). Linux X11.

- Result. Created and edited local parameters, saved and reopened a two-sheet project and checked resolved PDF text, stale rejection and undo/redo. Very long values can require zoom for legibility.
- Interaction. Checked first-launch Preferences, desktop Default Locations, all three New entries, Project Options via menu, panel button, project context and idle schematic O, direct edits and properties, spreadsheet paste, Refresh, dirty ERC interlock and visible title updates. Windows/macOS, broader preferences, other parameter consumers and hosted sources remain unverified.

### W01 / PRJ-001 · Empty local project and first documents · 2026-12-21

[Public tutorials and E1–6 acceptance criteria](retro-01-empty.md) · [review and test record](../verification/retro-01-empty.md). Linux X11 on disposable native projects.

- **Design result.** Filter reopened with a wired 10k resistor before PCB creation. Adding a PCB gave a 152.4 × 101.6 mm outline. One ECO added R1. Reopening and comparing gave zero changes. Board-first retained board bytes when adding a sheet. Adding an Output Job first retained settings without creating board data. All 31 subsets of missing standard references were rejected on tagged Power IO copies.
- **Interaction.** Exercised Empty, context Schematic, Project menu PCB, File menu Output Job File, PCB and Schematic, native Browse, Escape, conflict and retry, Recent, Undo/Redo, Validate and Execute. Distinguished active-editor Save from focused Projects Save with two dirty sources and separate hash checks. First save collects all draft names together. Copperfold supports one root board and one file containing multiple logical jobs. Additional menu permutations, other native platforms and live Altium comparison remain unverified.

### W01 / PRJ-001 · Local templates · 2026-12-21

[Public references and requirements](retro-01-templates.md) · [T1–4/T6 evidence](../verification/retro-01-templates.md). Linux X11 disposable copies.

- **Design.** Reused a two-sheet project twice, with changes to the closed source between runs. Verified separate identities, nested substitutions, job and library paths, title expressions on two-page PDFs, clean ECO after source relocation, optional files and independent job saves.
- **Interaction.** Tested Preferences at startup, Projects → Explore using a recorder, Apply/Cancel, Add via native chooser, server-only visibility, context Delete with external replacement, toolbar Delete after Refresh, Edit, startup and editor creation, parameter overrides and attachment selection. Removal retains supporting files. Untested native file managers and other OS interactions remain unverified. Document defaults have their own R01d2 gate.

### W01 / PRJ-001 · Local schematic defaults · 2026-12-21

[Data Management, document creation and template sources](retro-01-defaults.md) · [D1–3 review and evidence](../verification/retro-01-defaults.md). Linux X11 disposable projects.

- **Design.** A reviewed native Power IO sheet gave a new Sheet1 three drawings, a note and destination title fields. Reopened with no source. No bindings, components, junctions, labels or wires transferred. A default affects future desktop additions. Saved sheets own the copied decoration. Linked artwork updates and sheet parameter modes remain R06.
- **Interaction.** Startup and editor Preferences, folder Default, Add → From File, picker, Replace, confirm, Apply, Cancel, context Revoke and restart. File → New → Schematic, Ctrl+S cancel and retry. Removed and substituted files prompted recovery. Context Replace, native Windows and macOS and live Altium interaction remain unverified. Separate document types remain R01d2b–g.

### W01 / W07 / PRJ-001 · Local PCB defaults · 2026-12-21

[Public references and decisions](retro-01-pcb-default.md) · [P1–5 evidence](../verification/retro-01-pcb-default.md). Linux X11 disposable projects.

- **Design.** Reused a four-layer Power IO configuration with negative outline offsets, asymmetric mask, routed voids and an inner keepout. Verified source preservation, fresh identities, no electrical transfer, expanded job, stack and Gerber/NC output. A second PCB received 17 components and seven nets by ECO, retained a moved J3 and reopened with empty ECO. KiCad Dual import retained its own stack and shape with identical import report including estimated stack and unsupported scoped rule notices.
- **Interaction.** Startup and editor Preferences, Defaults button and context Add, context Replace and Cancel, Revoke and restart. File menu, Project menu and Projects right-click creation. Edited PCB1, canceled first save, observed selected layers, invalid name, retry and reopened output. Design → Update PCB, Validate, Execute, drag, Undo and Redo. Exact Altium inheritance, live comparison, macOS and Windows interaction remain unverified.

### W01 / W10 / PRJ-001 / MFG-001 · Local Output Job defaults · 2026-12-21

[Sources and requirements](retro-01-job-default.md) · [J1–5 evidence](../verification/retro-01-job-default.md). Linux X11 disposable fixtures.

- **Design.** Two logical jobs with contrasting all-copper and explicit choices. Fresh identities, correct links/order, save before PCB and multilayer adoption, direct unchecked vs assigned release validation, selected DRC folder, Gerber/NC, BOM and placement checked. Desktop/CLI/MCP agreement and independent CAM on the original release fixture. Changed resistor value and position verified in separate destination outputs.
- **Interaction.** Startup Preferences Set as Default, project context, File and Project creation, identity substitution, mapping confirmation, Settings Save As cancel and retry, root and entry Save, tab Close and discard, reopen without template, Add Job, Duplicate, F9 and Tools → Run. Second physical file remains a logical job. Workspace, native Windows/macOS and live Altium interactions unverified.

### W01 / PRJ-001 / DOC-003 / DOC-004 / DOC-009 · Draftsman defaults · 2026-12-21

[Public sources and acceptance](retro-01-drawing-default.md) · [T1–5 evidence](../verification/retro-01-drawing-default.md). Linux X11 disposable Power IO.

- **Result.** Printed both copper faces from Top at 2:1. Independently checked ten layer-specific pages with bounds dimensions after save, missing template, reopen and stack rename. Unexpanded All, clipped scale and stale drawing blocked publication. Guarded referenced foil identity and preserved literal names.
- **Interaction.** File, Project and project context, Templates… and Set as Default, review, explicit blank override, empty categories, Enter, picker cancellation, Escape, drawing Save As, view placement and Layer vs View Side, Save as Template, Import Changes from Tools and context, Undo and save. Local ANSI B and numeric scale substitute for Workspace and ratio selector. Other Defaults permutations and native non-Linux dialogs unverified. Full styling and template lifecycle remain for the 0.9.0 review.

### W01 / PRJ-001 / CMP-002 / CMP-009 · Footprint library defaults · 2026-12-21

[Public sources and acceptance](retro-01-footprint-default.md) · [F1–5 evidence](../verification/retro-01-footprint-default.md). Linux X11, isolated Power IO and v0.1.0 copies.

- **Result.** Designated layer appearance independent of active footprint. Two hand-placed lands and wizard BGA retained distinct Assembly visibility after save and reopen. Project wizard BGA through ECO, rotation, flip and reopen with no follow-up ECO. Hidden display layers left generated manufacturing hashes unchanged. Checked owner protection and stale saves.
- **Interaction.** File → New → Library, L, layer context, visibility, typed pair and display, Save As, Preferences template review, Tools → New Blank Footprint and Footprint Wizard, standalone reopen and discard. File → New → Component and project wizard handoff also exercised. Individual picker, context and shortcut permutations remain partially tested. Native non-Linux dialogs unverified. Metric wizard substitutes for pattern, unit, overlay and naming pages. R04 retains wizard breadth including IPC, layer profile management, full library transfer, definition-only roles and arbitrary mechanical artwork. No new physical PCB or KiCad layer semantics.

### W01 / PRJ-001 / CMP-002 · Symbol library defaults · 2026-12-21

[Public sources and rules](retro-01-symbol-default.md) · [S1–5 evidence](../verification/retro-01-symbol-default.md). Linux X11 and disposable Power IO.

- **Result.** Two-pin standalone library preserved coordinates across grid changes. Coincident hidden and visible terminals retained separate electrical data after drag, undo and file round trip. Inherited two different Symbol and Footprint profiles for one component, verified wired pins, ECO, PCB and compiled nets after reopen.
- **Interaction.** File creation, P P, repeated pin placement, Escape, Document Options, numeric validation, G and Shift+G, ID rename, Add, startup Defaults and explicit registration, View and per-symbol hidden controls, drag, Ctrl+Z and Ctrl+Y, changing fallback dialog, project editor save. Shared library versus per-project-component options and reverse grid cycle are provisional. Other context permutations, non-Linux pointer interactions, full pin primitive authoring, preset management and library transfer remain for R04.

### W01 / W10 · ActiveBOM ownership and defaults · 2026-12-21

[Public sources and contract](retro-01-bom-default.md) · [Linux X11 checks B1–6](../verification/retro-01-bom-default.md) · PRJ-001 CMP-003.

- **Design result.** On a v0.1.0 routed Power IO copy with a controlled fitted population, the editor and CSV agreed on 50 required and 60 ordered. The separate Project report showed two per board. Discarding member edits and removing the member preserved the saved approval. A new destination using its layout inherited no approval. A second project exercised all seven defaults together and read all seven saved members by ID.
- **Interaction.** Used File → New, + Create, first save cancellation, Projects Save and Close, double-click reopen, both alias paths, set controls, header resize and movement, quantity, search, order export, report generation, Defaults → Add → From File, changed-file warning, standard fallback and retry. Project submenu, project context creation and library update return not independently exercised by hand. Altium's separate first document and membership saves are grouped. Automatic Report Manager sourcing and broader purchasing remain open.

### W01 / W05 / W06 · Project constraint choice · 2026-12-21

[Public sources and contract](retro-01-constraint-mode.md) · [Linux X11 checks E1–5](../verification/retro-01-constraint-mode.md) · PRJ-001 RUL-002 RUL-003.

- **Design result.** Power IO with 12V and GND in Power. Saved and transferred to an empty PCB, repeated with a later PCB. Independent reload confirmed class and signal widths, via sizes and empty repeat ECO. Explicit top override retained. Renaming a net retained membership. Merging it blocked comparison. Direct Rules migration preserved all seven inspected net settings and board and sheet bytes.
- **Interaction.** New Project, persisted Advanced preference, template choice, Design menus, Ctrl-click, class context actions, lower editor, Ctrl+Q, tab and project saves, Validate and Execute, dirty checks from MCP, Refresh cancel and discard, Rules Apply and Cancel, document view and both return paths, migration warning cancel and confirm. Legacy desktop and CLI save checked separately. See record for test-only fault paths. Diagnostic and testpoint shortcuts and other platforms unverified in this run. R08 owns remaining directive, electrical, matrix and bulk editing checks.

### W01 / W12 · Find and switch local projects · 2026-12-21

[Public inventory O1–4](retro-02-open.md) · [Linux X11 results](../verification/retro-02-open.md) · PRJ-001 PRJ-005.

- **Design result.** Original Power IO retained one unsaved PCB edit through a failed switch while saving a schematic edit. Confirmed intentional discard only on success. Reopened three projects with clean ERC, DRC and available empty ECO. Checked two histories across paired windows, stale owner guard, changed target path, missing member retry and grouped first save.
- **Interaction.** Startup and File open, sort, filter, Enter, double-click, Alt+Up navigation, native Browse cancellation, ×, project drag-and-drop, Recent and older choices, close from Project and context, window exit, stale confirmation and Save As cancel. Failure remains visible with status hidden. Local single-project switch, drop and history limits are described in the contract. Pending generic Open and free documents R02b, groups and mixed history R02c, bulk save/close R02d, missing member repair R02e. Native Windows/macOS and exhaustive alternate menu paths unverified.

### W01 / W11 · Project document activation · 2026-12-21

[Public inventory N1–5](retro-02-documents.md) · [Linux X11 results](../verification/retro-02-documents.md) · PRJ-001 PRJ-005.

- **Design result.** Twelve sheets with duplicate basenames navigated without revision or file changes. Verified independent sheet and PCB saves, constraint owner drafts, externally replaced drawing and restored split camera. Reopened tagged Power IO with clean ERC, DRC and ECO.
- **Interaction.** Projects search, context Open All and Open All Schematic Documents, Project → Project Documents and Ctrl+Alt+O, keyboard selection modifiers, Window, tab order, history, middle close, Ctrl+F4 and cancel, Preferences restart and page resets. Subgroup and gesture permutations and other operating systems unverified. R02b2 owns library rows, R02b3 free documents, R02c cross-project navigation and R03 preview and general pane assignment.

### W01 / W02 · Project library documents · 2026-12-21

[Public inventory L1–6](retro-02-libraries.md) · [Linux X11 results](../verification/retro-02-libraries.md) · PRJ-001 CMP-002.

- **Design result.** A 74HC02 B instance on the child sheet reopened on its DIP-14 package. A custom pin and 2 mm pad survived deletion, Undo, Save All and reopen. Selective save refused an unsaved part dependency. Interrupted second-library save resumed after restoring access and rejected a foreign board edit.
- **Interaction.** Tree double-click, context Open, Libraries Open All, Ctrl+Alt+O mask, both panel restoration routes, filter and jump, PCB navigation, primitive targeting, paired Add and Ctrl+S, placement Escape, next gate and right-click exit. Independent authoring and direct PCB placement remain open. Untested routes and platforms remain unverified.

### W01 / W11 · General Open and free inspection · 2026-12-21

[Public inventory F1–5](retro-02-files.md) · [Linux X11 results](../verification/retro-02-files.md) · PRJ-001.

- **Design result.** Independent copies retained separate identities across twelve open files, seven native kinds and a project switch. Two single-file sheets stayed distinct. An attached edit survived cancelled and failed handoffs, then saved on a successful switch. Existing member aliases selected the current project document. Original source hashes matched.
- **Interaction.** GTK picker via File, Ctrl+O and Quick Access, drop with multiple errors, Project Documents, mixed tabs, keyboard history and reverse traversal, Close Project Documents and Ctrl+F4. Free inspection reports missing resources explicitly. F6 editing and R02d mixed close remain required. No native macOS or Windows observations.

### W01 W02 W03 W10 · R02b3b · Independent geometry editing · 2026-12-21

[Public sources and E1–4](retro-02-edit-files.md) · [Linux X11 checks](../verification/retro-02-edit-files.md) · PRJ-001.

- **Design result.** Saved and decoded a schematic segment at x=1600 mil and a PCB slide at y=750 mil. Identity, endpoints and optional data survived. A background host and a loose editor could not overwrite one another. Recovery to a new path preserved both versions.
- **Interaction.** GTK picker and drop, select then drag, unselected slide, Undo across sheets, tree and tab Save, Save Copy As, Save As, Ctrl+F4, toolbar Save All and staged OS exit checks. Mixed dirty projects require individual resolution pending R02d. E5–6 library editing and placement remain open. Native Windows, macOS and grouped tabs unverified.

### W01 W02 W03 · R02b3c · Independent libraries · 2026-12-21

[Public inventory E5–6](retro-02-free-parts.md) · [Linux X11 results](../verification/retro-02-free-parts.md) · PRJ-001 CMP-002.

- **Design result.** Independent decode verified a renamed pin, an edited pad beside unchanged BGA, two wizard footprints and a shared multipart package after offline reopen. Verified hidden power, a mirrored endpoint pair and a wire edit after removing the source. Library placement creates an independent sheet when no sheet is open. This supersedes the temporary L6 closed-sheet rule.
- **Interaction.** Tested SCH and PCB Library controls, Tools, list context wizard, double-click, Delete, Cancel Edits, Save As, placement with Tab, Resume, Space, Shift+Space, X, repeated click, right-click and Escape. Additional authoring, updates from source, clipboard transfer and the unfilled triangle in the imported NOR body at high zoom need R04 review. Free views retain template graphics without displaying them. PCB library placement remains under R10. Native Windows and macOS gestures unverified.

### W01 · R02b4 A · Supporting documents and project order · 2026-12-21

[Public inventory M1/M3–6](retro-02-membership.md) · [Linux X11 results](../verification/retro-02-membership.md) · PRJ-001 PRJ-005.

- **Design result.** Power IO retained the six original native documents byte for byte. Attached MCP reported order changes, four attachments persisted after exclusion and restart at revision 11. External originals and the nested fixture stayed intact. A missing supporting folder allowed exclusion without deletion.
- **Interaction.** Project menu, context picker, multiple selection, corrected duplicate destination, drag, search, filtered Remove All cancellation, explicit deletion, keyboard focus and missing rows exercised. Double-click and Explore used a substitute opener. Real application associations, Windows and macOS unverified. Native transfers and mixed batches remain required in B.

### W01 W02 W03 W06 W10 W12 · R02b4 B · Native membership · 2026-12-21

[Public inventory M1–6](retro-02-membership.md) · [Linux X11 evidence](../verification/retro-02-membership.md) · PRJ-001 PRJ-005.

- **Design result.** Two label sheets joined four pins. Adding a port sheet split them into local pairs. A second matching port joined only the port sheets. Removing both restored the original pin group. All seven native types transferred together. A relocated routed project retained connectivity, empty ECO, clean DRC and required Copy Files input. KiCad Dual retained its board summary and pin groups. A matched 74HC02 definition and explicit assignment produced one 14-pad package in engine tests.
- **Interaction.** Project menu picker, multiple selection, before/after net preview, free and project context commands, drag to join, open-tab detachment, cancellation, dependency refusal and template creation exercised. Native transfers require clean state and clear design undo after confirmation. Swap mappings that cannot be verified are refused. Automatic independent sheets refuse mixed hierarchy, imported scope, local power and buses pending R07. Windows and macOS unverified.

### W01 / PRJ-001 · Switching between open project copies · 2026-12-21

[Public inventory G1, G3, G5](retro-02-groups.md) · [Linux X11 evidence](../verification/retro-02-groups.md).

- **Design result.** Two routed Power IO copies with identical internal IDs retained separate J1 edits. Ctrl+S saved only the active sheet. Save All persisted both through reopen. An intervening client edit invalidated a pending discard. A separate background owner kept its unsaved change after a refused open.
- **Interaction.** Mixed drop, Projects context commands on inactive owners, Ctrl+Alt+O with Ctrl and Shift selection across projects, Window menu, Ctrl+Tab, selective Close Documents and window exit exercised. Saved group lifecycle, extended recents and inter-project transfers remain open. Native Windows and macOS unverified.

### W01 / PRJ-001 · Saved groups, history and restart · 2026-12-21

[Public inventory G2 and G4](retro-02-groups.md) · [Linux X11 evidence](../verification/retro-02-groups.md).

- **Design result.** Reopening a changed group with Save restored both project paths and the new J1 value. Replacement refused stale owners and preserved the prior session. Five ordered tabs and active selection survived restart. Replaced files and changed membership drew warnings. Partial Save All reported remaining work.
- **Interaction.** Group context Save As, native File → Open Project Group, multi-file Ctrl+O, mixed drops, Ctrl selection and Open Selected Documents, nine indexed items, last-project close with a free file, Cancel, OS exit, independent restore options and startup Ctrl exercised. Save As needs a fresh name. Group load is synchronous. Native Windows, macOS and Wayland unverified. Integrated transfer, larger groups and alternate routes remain for C.

### W01 / PRJ-001 / CMP-002 · Transfer documents and place across owners · 2026-12-21

[Public inventory G6](retro-02-groups.md) · [Linux X11 exercise](../verification/retro-02-groups.md).

- **Design result.** Copied Beta, moved Alpha, verified source and destination pin groups and detached original on reopen. Placed two 74HC02 units in another project, checked package terminals offline and retained attribution on onward transfer. Unassigned U3 yielded one blocked ECO addition on the routed copy.
- **Interaction.** Name and wrong-category drops, Move preview, cancellation, free Add to Project, SCH Library filter and Place, floating preview veto after source edit, undo/redo, Ctrl+S guidance, Save All and restart. Copy default and separate source exclusion are local safety choices. Requires clean transfer inputs and explicit footprint assignment for foreign placement. Native Windows and macOS unverified.

### W01 / PRJ-001 · Selective publication and close · 2026-12-21

[Public inventory S1–2](retro-02-save.md) · [Linux X11 exercise](../verification/retro-02-save.md).

- **Design result.** First saves of Multivibrator schematic and PCB, independent board change, mixed save and discard across matching project copies, verified hashes and reopened contents. An interrupted two-file save blocked discard, retained the open session and completed on retry without changing the previously written sheet. Legacy MCP saves exercised with and without revision guards.
- **Interaction.** Tree Save As and Save, filtered category actions, modified tab and editor toolbar Save, File and Quick Access Save All, window close, name/path selection with Ctrl and Shift, context decisions, Cancel, Esc, stale client refusal and retry. Linked changes require review. Grouped tabs tracked under R03. Native Windows and macOS interactions unverified.

### W01 / PRJ-001 · Document Save As and Save Copy As · 2026-12-21

[Public inventory S3, B1–5](retro-02-save.md) · [Linux X11 exercise](../verification/retro-02-save.md).

- **Design result.** Verified stable identity and preserved originals on seven kinds, nested child pin groups, independent inspection copies, distinct routed edits, retained history across directory changes and save/reopen. A copy of one member can still need its project.
- **Interaction.** File and Projects context routes, native picker, suffix completion and error, right-click activation, backup notice, late change refusal with retry, Ctrl+Z/Y and subsequent Ctrl+S. Native replacement commits the parent link immediately. A named external path offers a backup. Multiple logical jobs share a file. Template conversion tracked under DOC-004. Native Windows and macOS and unexercised alternates remain unverified.
- **Open under PRJ-003.** R02e H2 owns identification of unused archive copies left by failed first replacements.

### W01 / PRJ-001–002 · Local Save Project As · 2026-12-21

[Public inventory S4 and C1–8](retro-02-save.md) · [Linux X11 exercise](../verification/retro-02-save.md).

- **Design result.** Reopened five independent working copies with original folders offline. Compared hierarchy pin groups, all seven document types, RC simulation deck, ERC, DRC, ECO and fabrication output payloads. Only the owner IDs, session IDs and corresponding report hash changed in the routed export.
- **Interaction.** File and inactive project context Save Project As, sibling folder and dependency preview, stale input rejection, scoped save, Escape, active copy and separate Save Project Group. Copperfold requires a self-contained folder and new identity. Project Packager archives remain a separate PRJ-002 gap. R03 must fix an expanded horizontal scrollbar intercepting clicks over document tabs. Other platforms unverified.

### 2026-12-21 · W01 PRJ-001 · Rename and combined save workflows

[Altium Document Renaming](https://www.altium.com/documentation/altium-designer/managing-project-documents) and [Saving](https://www.altium.com/documentation/altium-designer/saving-projects-documents), checked 2026-12-21. [Contract](retro-02-save.md) and [evidence](../verification/retro-02-save.md). Linux X11 with disposable projects.

- **Design result.** Renamed a closed PCB, hierarchical child, nested sheet, project twice, inactive simulation project and named group. Compared member bytes and IDs, compiled pin groups, RC deck, saved versus pending membership and scoped Git checkout. Reopened the group. Verified interrupted-state refusal with surviving manifest names.
- **Interaction.** Used direct Projects Rename and History & Version Control → Rename, selected stem, invalid extension then corrected name and Enter. Edited J1 through MCP, renamed its sheet, undid, renamed project, redid, saved and verified the value. Verified the combined submenu after fixing a duplicate. Storage Manager F2 belongs to R02e H3 and child symbol actions to R07a. Native Windows and macOS, every alternate entry per member type and licensed comparisons unverified.

### 2026-12-21 · W01 PRJ-003 · Automatic backup and history retention

[Data Management](https://www.altium.com/documentation/altium-designer/preferences/data-management), [Saving](https://www.altium.com/documentation/altium-designer/saving-projects-documents) and [Storage Manager](https://www.altium.com/documentation/altium-designer/using-external-version-control/storage-manager-panel), checked 2026-12-21. [Contract](retro-02-recovery.md) and [evidence](../verification/retro-02-recovery.md).

- **Design result.** On Linux fourteen rapid saves retained every pre-save sheet byte in native and ZIP archives. Two same-name projects with identical document IDs produced four separate recovery copies. One further schematic edit added one copy. A restart preserved prior slots and a later ordinary save used the next sequence. All working files still had their initial hashes before explicit save.
- **Interaction.** Startup and editor Preferences → Data Management, one-minute timer, optional history, Apply, reset, Cancel, idle wake, Show recovery copies, Extract copy and File → Open or Ctrl+O. Isolated sheet and board opened for inspection with missing library warnings. Manual project reconstruction needs matching companions. Live timer on every document kind, native power loss, Windows and macOS unverified. Storage Manager comparison and missing-file repair remain in R02e B–D.

### 2026-12-21 · W01 PRJ-001 PRJ-003 · Storage Manager

[File and version controls](https://www.altium.com/documentation/altium-designer/using-external-version-control/storage-manager-panel) and [graphical comparison](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized) checked 2026-12-21. [Contract](retro-02-recovery.md) and [review](../verification/retro-02-recovery.md).

- **Design result.** Reverted J1 to the exact original Power IO sheet, preserving the previous state with a label and advancing the session. Git staging stayed independent of folder copy, rename and revert. Shared history, incompatible drawings and invalid revision claims were protected in independent retests.
- **Interaction.** Linux X11 View → Panels → Storage Manager, Ctrl-select versions, Compare, linked component highlighting and text navigation, Apply Label, Revert to, F5, context Copy/Paste and F2. Unverified entries include every alternate menu on every file type and native Windows and macOS. Design previews use current libraries or embedded definitions. Missing dependencies limit graphics. An invalid archive currently hides other versions for that document. R02e C must allow inspection of valid candidates without trusting a corrupt one. R02e D rechecks registered-file deletion and repair.

### 2026-12-21 · W01 PRJ-002 PRJ-003 · Interrupted saves

[Altium PCB recovery guidance](https://www.altium.com/documentation/knowledge-base/altium-designer/file-type-not-recognised-when-opening-a-pcb-document) and [Auto Save test](https://www.altium.com/documentation/knowledge-base/altium-designer/validate-auto-save-backup-recovery-file-creation) checked 2026-12-21. [Spec](retro-02-recovery.md) and [checks](../verification/retro-02-recovery.md).

- **Design result.** Six termination boundaries on five fixture copies. Recovered the mixed state with prior member bytes and current support files. Checked offline payloads, hierarchy, ERC, DRC, ECO, non-JSON manufacturing payloads and default RC simulation deck. Successfully extracted from a usable temp beside a broken one, older ZIPs beside a broken one and a local Git revision alone.
- **Interaction.** Linux X11 startup, File → Open Project → Browse, recovery diagnostics, Cancel back to the existing editor, explicit selection and opening a new folder. Legacy journal completeness cannot be guaranteed. Salvage substitutes one member at a time. Native Windows, macOS, controller power failure, every recents entry and simultaneous loss of multiple unrelated documents unverified.

### 2026-12-21 · W01 PRJ-002 · Repair missing project members

[Altium missing documents](https://www.altium.com/documentation/altium-designer/managing-project-documents) and [System settings](https://www.altium.com/documentation/altium-designer/preferences/system) checked 2026-12-21. [R02e D evidence](../verification/retro-02-recovery.md).

- **Design result.** On disposable Power IO copies, repaired a hierarchical sheet and library together, compared bytes and pin groups, relinked a board inside its project and recovered the registered board from Git without disturbing a staged file. A missing PDF allowed editing. Changed or corrupt libraries stopped stale DRC. The eight historical R02 MCP paths preserved the original J1 value across edit, save, local restore and reopen.
- **Interaction.** Linux X11 Projects missing rows, Update File Path, combined review, Apply, Restore document from VCS, F5, exact-path Add Existing with No then Yes, retry after a concurrent MCP edit, Undo and Save All exercised. Copperfold uses a dedicated inspection view during required source loss. Native Windows and macOS, all grouped and shell entry routes, preference restart, actual process interruption during repair and partial folder deletion remain unverified.

### 2026-12-21 · W01 PRJ-002 PRJ-003 · Recovery follow-up

[Managing project documents](https://www.altium.com/documentation/altium-designer/managing-project-documents) and [System preferences](https://www.altium.com/documentation/altium-designer/preferences/system) checked 2026-12-21. [Review and exercises](../verification/retro-02-recovery.md).

- **Interaction.** On Linux X11, Advanced → Modified, Apply, Cancel and restart disabled managed repair. Offline recovery showed one diagnostic per distinct cause and opened a separate copy. Reset from startup and restart restored managed repair. Switching between two identically named projects in a group preserved their separate views. Local History inspection reported two retained copies totalling 65536 bytes. Untested alternate shell and group entries and other operating systems remain open.
- **Design result.** Original missing board stayed absent after recovery to a copy. Conflict and staged deletion refused with unchanged Git index. Three process interruptions during a combined repair retained only complete files and retry restored the exact pin groups. Partial deletion stopped on a changed second file and fenced DRC.

### 2026-12-21 · W11 ENV-001 · Desktop layouts

[Panel modes](https://www.altium.com/documentation/altium-designer/working-with-panels), [View preferences](https://www.altium.com/documentation/altium-designer/preferences/system) and [shortcut tables](https://www.altium.com/documentation/altium-designer/shortcut-keys) checked 2026-12-21. [Paired checks](../verification/retro-03-panels.md).

- **Design result.** Linux X11 under KWin. Restored a native floating window at the same bounds, reset and recalled bench without modifying the named copy. A corrupt automatic row fell back to the explicit choice without replacing the file. The local project tutorial kept the unrelated Power IO files unchanged. Paused schematic placement through floated Properties produced R2 at 2k2 and Undo returned to a clean session. Query undo remained owner-specific.
- **Interaction.** Exercised dock and popup buttons, split a tab group, dragged it to top and bottom, moved a native window outside the editor, Ctrl drag, F4, Shift+F5, F11, F12, Shift+F12 and caption double-click. Accessed Navigator from the PCB status and View menus. Native window behavior depends on the window system. Physical monitor transitions, cross-DPI changes, compositor transparency, full pointer pass-through, Wayland and Windows/macOS interactions and unexercised alternate command paths remain unverified.

### 2026-12-21 · W11 W14 ENV-002 · Document windows

[Window management](https://www.altium.com/documentation/altium-designer/opening-projects-documents), [preferences](https://www.altium.com/documentation/altium-designer/preferences/system) and [cross-probing](https://www.altium.com/documentation/altium-designer/sch-pcb/cross-probing-selecting) reviewed 2026-12-21. [DW1–7](retro-03-windows.md) · [evidence](../verification/retro-03-windows.md).

- **Design result.** Linux X11/KWin. Paired and detached routed Power IO J3 pin 1 and pad 1 cross-probed +5V. D1 and R1 highlighted together. Five projects tiled and reunited. Title-bar focus prevented background deletion across copied owners. Focused tests exercised mixed selective close, cancellation, stale revision and failed write retry. Native mixed close scope, exact free bytes and Save As through a restored layout still need a desktop exercise.
- **Interaction.** Exercised lower overflow label, inactive context menu, both split orientations, divider, Fit, Shift+F4, tab drags, both detach routes, Arrange, minimized restore, Merge All, Ctrl+Tab and reverse, Alt+Left, Alt+F5, Ctrl+F4, Alt+F4, Tools cross-probing and Shift-click. Grouping and multiline at high DPI, preference restart, paused placement with floating Properties, library full screen, real monitor transitions, Windows and macOS remain unverified. Without display topology, placement may fall back to primary. R03b-I owns icon previews and tree options. R03b-S owns Stackup.

### 2026-12-21 · W11 W14 ENV-002 · Project and Document Insight

[Design Insight](https://www.altium.com/documentation/altium-designer/design-insight), [Projects preferences](https://www.altium.com/documentation/altium-designer/preferences/system) and [connectivity](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity) read 2026-12-21. [IN1–5](retro-03-insight.md) · [review](../verification/retro-03-insight.md).

- **Design result.** Linux X11/KWin. Previewing copied projects preserved 36 native files. Addition positions survived saving and reopening three new sheets, independent of the displayed order. Project validation showed 17 components and 7 nets. Git badges distinguished tracked, staged, untracked and unknown membership. Legacy order approximates original chronology. Thumbnails simplify geometry.
- **Interaction.** Exercised Preferences, project and individual icon hover, project grid paging, unseen board prompt, grouped tabs, inactive project activation, Escape, tree reorder, validation, net double-click and Clear Filter. Physical high-DPI displays, all floating edge cases, repeated channels, delayed storage, all click and expansion combinations and other OSes unverified. R03c/d own further navigation, graph and auxiliary previews. R07 owns automatic sheet numbers.

### 2026-12-21 · Retrospective scope clarification

The [deferred capabilities register](../plans/deferred-capabilities.md) supersedes earlier assignments of adjacent R03 and R07a work. Review missing interaction and recovery steps of the historical workflows in full. Keep independent tasks visible for their named owners, with no verification credit until exercised.

### 2026-12-21 · W11 W14 LAY-002 LAY-009 · Stackup document

[Manager](https://www.altium.com/documentation/altium-designer/pcb/defining-layer-stack), [layer tabs](https://www.altium.com/documentation/altium-designer/pcb/your-view-of-the-board) and [tutorial](https://www.altium.com/documentation/altium-designer/tutorial/creating-configuring-pcb-document) checked 2026-12-21. [LS1–5](retro-03-stackup.md) · [review](../verification/retro-03-stackup.md).

- **Design result.** Linux KWin/X11. Save to PCB left disk unchanged. Save All persisted independent mask, foil and dielectric labels and symmetry with the original implicit 2.3 mm mechanical setting. Tutorial labels are local examples. A four-layer disposable KiCad import retained both 12 µm masks, gap properties and 1.6 mm excluding masks. Independent native reload checked the data. Focused tests covered partial output-job failure and retry.
- **Interaction.** Exercised Design and layer-tab context, grid, F11 Properties, Material, Thru 1:2, unit cycling, dirty Cancel, Save to PCB, split, detach, context Close, keyboard close, main and detached modal shortcuts. Unverified routes include loose and read-only boards, grouped middle-click, physical display changes, restart placement, Windows and macOS. [DC-010–014](../plans/deferred-capabilities.md) track deeper stack construction.

### 2026-12-21 · W11 W14 ENV-003 · Navigate during an edit

[Navigation](https://www.altium.com/documentation/altium-designer/navigating-document), [interactive routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive), [contract and shortcut references](retro-03-navigation.md) and [Linux evidence](../verification/retro-03-navigation.md).

- **Design.** Disposable tagged Power IO files matched after a paused route, navigation, help and cancellation. Zoom Last restored matching canvas crops after one middle drag with a pause and after Area. Applied wheel bindings survived cancellation of a later draft and restart in a different project.
- **Interaction.** X11/KWin. Tested Z, Zoom Last, Area, numeric factor rejection, Ctrl+PgUp/PgDn, J3 and J3-3 Jump, Ctrl+W, Tab, Shift+F1, Resume and Esc. Synthetic wheel press and release deliver two events. Physical wheel cadence and Windows/macOS interaction remain unverified. X11 drops with missing paths before delivery can disappear. Retry via File → Open after restoring the path.

### 2026-12-21 · W02 W07 W08 W11 W14 · Selection, inspection and cross-probing

[Selection Filter](https://www.altium.com/documentation/altium-designer/selection-filter), [similar objects](https://www.altium.com/documentation/altium-designer/using-find-similar-objects-tools), [cross-probing](https://www.altium.com/documentation/altium-designer/sch-pcb/cross-probing-selecting), [full interaction contract](retro-03-selection.md) and [review and verification](../verification/retro-03-selection.md).

- **Design.** Linux disposable Power IO copies. After save, independent native object readback found only three capacitor values changed among 17 components, and only 35 track widths changed among 103 PCB records. CLI and MCP returned the same seven fabrication testpoint IDs as the archived CSV. Paged object discovery rejected the stale cursor after an edit.
- **Interaction.** Exercised F12, Enter, favorite, helper, Shift+F and footprint Same, Apply, OK, undo/redo, List Matches, row range, copy, horizontal split, Ctrl+Shift+X, Ctrl+A, F11 and type narrowing. Second-owner and repeated-channel combinations need additional physical desktop coverage. Windows and macOS unverified.

### 2026-12-21 · W02 · Acquire and place a part

[Public references and AC1–6](retro-04-parts.md) · [Linux evidence and review](../verification/retro-04-parts.md) · [DC-018, DC-038–044](../plans/deferred-capabilities.md)

- **Design.** Empty native projects, disposable Power IO and repository fixtures. Two public 0603 resistors retained manufacturer, value, tolerance, power and footprint through ECO and offline assembly BOM. Chosen local supplier packaging remained separate. Verified STM32 48 pads, four NOR gates plus supply as one 14-pad package, corrected arc fill, repeat import, stale edit rejection and recovery after failed catalog refresh.
- **Interaction.** X11/KWin. P,P, Place menu and context, Active Bar, search from Panels, focused-row Enter, repeat placement, single drop, Esc, compact results, selecting another offer, inspecting models and canceling overwrite exercised across the review. Mouser and credential tests used controlled substitutes. Tutorial BC547CG, exact manufacturer capacitor and header, live supplier accounts, other platforms and unobserved alternate paths remain unverified.

### 2026-12-21 · W02 W04 W06 · Edit, reuse and annotate a circuit

[AC1–6 and public sources](retro-05-editing.md) · [Independent tests and Linux exercises](../verification/retro-05-editing.md) · [DC-031–032, DC-045–051](../plans/deferred-capabilities.md)

- **Design.** Tagged Power IO copies. R1/D2 reuse kept bindings and fresh IDs. J3 Drag changed four wires and preserved an empty comparison. Move produced four updates. Repairing references through annotation restored all original schematic collections and left the board byte-identical. J1 footprint reassignment cleared ERC using legacy number matching. Package completion rejected conflicting shared returns. Swaps rejected shorted destinations. Valid 74HC02 A/B swap persisted through pending, discard, undo and back-annotation.
- **Interaction.** Linux X11/KWin. Tab, custom Q1, X, mirrored Q2, hide/show, Ctrl+X/C/V, reference click, Esc, Ctrl+R repeated, Ctrl+Space and X while dragging a branch, Resume, Enter, Ctrl+Z, Ctrl reversal on J3, Project validation, Messages, Tools annotation through Validate and Execute, Jump U1B and PCB interactive part picks. The prefix test used an existing symbol. Alternate paths and density model coverage in the record remain unverified.

### 2026-12-21 · W03 · Wire, label and repair Power IO

[Public references and acceptance cases](retro-06-wiring.md) · [Review and limits](../verification/retro-06-wiring.md) · [Native connectivity](../adr/0120-native-schematic-connectivity.md)

- Design result. On tagged copies the IO_IN cut changed 28 wires to 29 and undo restored the original objects. Four +5V branches followed the rail. R2 and U3 cut two contacts each. The two-sheet PDF preserved separate sheet sizes. New local AGND and agnd joined each other while isolated analog ground stayed separate. Reloading the original native file preserved its earlier grouping. Unsafe cuts at bare crossings failed atomically. All 13 original wiring MCP commands exercised.
- Interaction. Linux X11 desktop, Properties A4 portrait, Save All, G, Shift+E, Ctrl+W, Shift+Space, P N, Tab, resume, repeated D01/D02, inline rename, held Insert and Delete, Edit → Break Wire with grid, fixed and segment previews, Enter, click, Escape, blocked drag and undo. Remaining unobserved paths are listed in the review. Separate goals DC-052 through DC-058 remain open.

### 2026-12-21 · W03 · Relocate a sub-circuit and maintain sheet links

[Hierarchy contract and dated references](retro-07-hierarchy.md) · [Desktop and API checks](../verification/retro-07-hierarchy.md) · [Automatic scope](../adr/0121-automatic-hierarchy.md)

- Design result. Tagged Power IO transferred TP4 and U2, retaining all 17 component identities, 35 bindings and PCB bytes. Parent and child reopened after interface repair and rename with clean ERC, DRC and empty ECO. First link to a saved independent sheet preserved its bytes. A standalone port caused one interface error and a matching entry cleared it. Two undos restored the prior drawings. All seven original hierarchy MCP operations exercised.
- Interaction. Linux X11. Project child creation, Edit → Refactor, destination placement, child save confirmation, Active Bar two-corner symbol, Tab and repeat entries, Design population, Sheet Symbol Actions comparison, unmatched filter, Ctrl/Shift pairing, Enter and Escape, navigation, reciprocal pin focus and child rename. New paired symbols have an immediate native child. See DC-009, DC-025 and DC-059–065 for separate capabilities. DC-055 remains partial for compiled multi-channel focus.

### 2026-12-21 · W04 and W05 · Validate, navigate and repair

[Validation contract and public references](retro-08-validation.md) · [Evidence and limitations](../verification/retro-08-validation.md) · [Project settings and targets](../adr/0122-validation-targets.md)

- Design result. Tagged Power IO returned three distinct Passive × Unconnected findings after deleting a shared return wire. Undo restored clean ERC. Removed 12V_INPUT while preserving VIN12 and original schematic objects. Transferred +5V minimum 0.60 mm, seven narrow tracks, inherited reset, clean DRC and empty comparison. Rejected conflicting inherited widths through edit, removal and selective ECO. Independent duplicate-pad engine test returned both pins.
- Interaction. Linux X11 Project and Projects validation, Options, Connection Matrix, error vs warning display, Panels → Messages, row and detail navigation, stale state, correction, rerun, Source Rules and ECO. Independent managed unit conversion and cell menu checks. See review for unobserved entries. DC-066–068 remain open.

### 2026-12-21 · W06 · Revise a populated board

[Contract and dated references](retro-09-eco.md) · [Checks and limits](../verification/retro-09-eco.md) · [Physical links](../adr/0123-component-links.md)

- Design result. Recovered two package links on tagged Power IO. Completed a routed split and merge through the current two-track and arc repair, reconnected J3, saved and reopened. Clean ERC, DRC and comparison. Verified per-net identity and loop policy, numbered swap assignments, stale and malformed proposal rejection.
- Interaction. Linux X11 schematic Update and PCB Import Changes, manual and automatic Component Links, focused Space and partial application, validation and retained receipt, cross-probe to U1B pin 4, Update Schematics on a saved request, inline rename and Ctrl+W. Comment criterion unavailable. See review for untested paths and DC-069–075.

### 2026-12-21 · W07 and W14 · Board editing and inspection

[Contract and dated sources](retro-10-board.md) · [Checks and limits](../verification/retro-10-board.md) · [Pad faces](../adr/0124-pad-faces.md)

- Design result. Tagged Power IO edge edit plotted at 55 mm. Connected TP4 drag survived save and reopen. Locked overlay and oversized layer land refused unsafe board moves. Checked plated and unplated drills on the isolated straight KiCad control. The original Dual arc comparison remains open.
- Interaction. Linux X11 board planning, edge slide, mid-drag break, Choose Component pickup, pad overrides, dual-unit measurement and clipboard, Messages recall and single-layer switching exercised. See R10 for unverified alternatives and DC-076–084.

### 2026-12-21 · W08 · Manual routing and revision

[Contract and dated sources](retro-11-routing.md) · [Checks and remaining gaps](../verification/retro-11-routing.md) · [Routing history](../adr/0125-routing-clicks.md)

- Design result. Tagged Power IO and Catalog Power IO. Verified electrical repair and removal of VIN12, via drill and mask readback, annular and foreign-net refusal, exact rail restoration, retained No Net joints and blocked reversal. Independent KiCad comparison on an isolated routed arc measured 1.18 µm maximum deviation.
- Interaction. Linux X11 menu and Ctrl+W routing, Enter, per-click Backspace, Escape, layer selection, Shift+R over TP1–C1, two slide pickup locations, branch and junction, save and reopen. See R11 for limitations and DC-084–094. Direct numeric keypad layer selection unavailable. Use Ctrl+L.

### 2026-12-21 · W09 · Inspect DRC results and testpoint coverage

[Contract and sources](retro-12-checks.md) · [Verification](../verification/retro-12-checks.md)

- Design result. Tagged Power IO. Two probe-rule changes yielded one usage error, assigning another +5V site restored eight fabrication and six assembly contacts. Prohibiting +5V on both stages retained three diagnostic entries and excluded them from contact CSVs. Confirmed release failure and clean control. Group drill change retained lands and undo restored all eight vias.
- Interaction. Linux X11 Tools → Design Rule Check, capped report and link, Testpoint Manager, scoped clearing, unit conversion, copied J2-1 and located Bottom, Hole Size Editor, OutJob F9 and attached export comparison. See R12 review for specific unobserved paths and DC-095–100.

### 2026-12-21 · W10 · Verify population-specific output and registration

[Contract and sources](retro-13-outputs.md) · [Checks and limits](../verification/retro-13-outputs.md) · [Validation](../adr/0126-output-validation.md)

- Design result. Economy and dim generated 15 and 17 placements, 20 and 24 Top Paste openings, otherwise identical Gerbers. Unique consolidated headings and physical child revision vectors verified. Independent registration and fabrication readback covered both faces, drill hits and ten negative controls.
- Interaction. Linux X11 C then V, component context and checkboxes, comparison copy, independent job population, Gerber remove/undo, folder context and F9, Generated Output recheck, replacement and reopen. See R13 for unverified alternatives and DC-101–105.

### 2026-12-21 · W01–14 · Reconcile the first-board journey

[Contract and dated public sources](retro-15-reconciliation.md) · [Tagged case index](../verification/retro-15-inventory.md) · [Package and edits](../verification/retro-15-reconciliation.md) · [Logic Light](../verification/logic-light/README.md#r15-linux-rerun--2026-12-21)

- Design result. Linux x86-64, 57d94ea. Packaged and tagged board copies survived edit and offline restart. TP6 preserved the original routes, R1 returned to density A with unchanged traces and the separate series edit replaced two tracks. The blank-project build yielded five independently checked electrical groups. STM32 retained all 48 assigned pads offline.
- Interaction. Isolated X11, no-argument Open, Projects, Components search, place, validate and execute ECO, Ctrl+W, cancel and resume, locate and repair, Undo/Redo, failed Save All and retry, F9 job and fresh reopen. See each report for actual entry paths, substitutions and observation limits. Native Windows and macOS interaction and wheel cadence remain unverified.

### 2026-12-22 · IO-001 · Inspect and publish a KiCad snapshot

[Contract and public references](retro-q01-wizard.md) · [Independent checks and limitations](../verification/retro-q01-wizard.md) · [Publication](../adr/0128-import-publication.md) · [Separate migration tasks](../plans/deferred-capabilities.md#discovered-during-the-020-review)

- Design result. Linux X11 on copies of Dual, three sheet occurrences and one exact connected group. CLI mismatch controls, four ordered copper layers, correct source attribution, successful offline reopen, optional one-track repair and separate microvia consent. Recovery exercised on short writes and destination replacement.
- Interaction. File → Import Wizard at startup and on an edited project, path entry, chooser cancellation, Tab and Enter, Back, Next, review, retry and Finish. Projects → Channel, move component annotation, fail and retry Save All while another import is open. See Q01 for gesture coverage. Full geometry translation and platform equivalence remain separate checks.

### Q02 · Imported placed parts and repeated sheets · 2026-12-22

- Result. Linux Dual copies. Checked pad and slot output, local variants, both transfers, channel marks, family paper sizes, moved board and opt-in repair against [translation evidence](../verification/retro-q02-translation.md).
- Interaction. Components → Import from File, chooser cancel, search, preview, hover, placement and repeat, Space, undo/redo, Properties, channel tabs, ECO and Design → Move Board. [Public references, scope and differences](retro-q02-translation.md). Per-reference acquisition and repair are Copperfold alternatives. No untested alternate commands or platform behavior inferred.

### Q03 · W03-03 repeated sheet retest · 2026-12-22

- Design result. [Linux copies and checks](../verification/retro-q03-channels.md). Reused IO on routed Power IO through a six-row transfer. Checked five physical packages per shared part, independent signal groups, physical report positions, original routing, isolated interface repair, unsafe partial-save BOM refusal and recovery.
- Interaction. [Public reference inventory and boundaries](retro-q03-channels.md). Design and Sheet Actions chooser, Escape and right-click cancellation, parent save, Ctrl+click navigation, compiled tabs, Navigator → pin → PCB → back, context and project-wide synchronization, Project and project-context validation, ECO, dragging staged TP4_IO2, read-only feedback and Undo. Retiring saved channels and configurable physical naming remain separate work.

### Q04 · LAY-005 positive pours · 2026-12-22

- Design result. [Linux checks](../verification/retro-q04-pours.md) cover imported restrictions, island thresholds, pad and via contacts, cutouts, priority, DRC, independent film connectivity and saved rebuilds. Unsupported overlay restrictions stop before publication.
- Interaction. [Public reference and differences](retro-q04-pours.md). X11 Place, Tools and context actions, vertex and draft feedback, closure, manager, visibility, shelf, repour and Undo on fixture copies. Unexercised alternatives and other platforms unverified. [DC-124 through DC-127](../plans/deferred-capabilities.md) retain broader editing, administration and pour policy gaps.

### Q05 · MFG-005 fabrication films · 2026-12-22

- Design result. [Linux fixture checks](../verification/retro-q05-fabrication.md) include registered overlays, routed and individually tented vias, slivers, two-sided edge and cutout clipping, slot endpoints, mask and paste geometry, identical direct and job output and failed publication recovery.
- Interaction. [Public references and differences](retro-q05-fabrication.md). X11 Mounting Holes, face toggles and Undo, interactive layer changes and Properties, File → Fabrication Outputs with occupied-folder retry, double-click setup and F9. CLI transfer only. No alternate entry or non-Linux claim. See [DC-079 and DC-128–130](../plans/deferred-capabilities.md).

### Q06 · ENV-003 page navigation during editing · 2026-12-22

- Design result. [Linux evidence](../verification/retro-q06-zoom.md). Reconnected J1 and F1 independently in both editors with stationary pointer after zoom. Clean ERC and DRC on respective copies. Navigation alone left project revision unchanged. Imported four-layer Dual and child sheet retained anchors and reversible steps.
- Interaction. [Reference and engineering choices](retro-q06-zoom.md). X11 Projects activation, View commands, plain and Shift Page presses, Ctrl+PgDn, wheel, right drag, Zoom Last, component overshoot and wire and route completion and cancellation. Physical input, other desktop systems and untested alternatives remain unverified.

### Q07 · SIM-001–004 simulation dashboard · 2026-12-22

- Design result. [Linux evidence](../verification/retro-q07-simulation.md). Verified divider, AC, transient, channel identity, model fit, saved source references and invalid solver responses on disposable copies. Probe interaction continues in Q08.
- Interaction. [Public references and controls](retro-q07-simulation.md). X11 Simulate menu, Panels, F9 on sheet and dashboard, model search, source editing, plot cursor, verification errors and unsaved experiment recovery. Alternate entries and other platforms remain unverified.

### Q08 · SIM-003–004 graphical probes · 2026-12-22

- Design result. [Linux evidence](../verification/retro-q08-probes.md). Signed divider, pulse, channel-specific probe, stale anchor rejection and Undo, persisted disable, offline solver selection, malformed package inputs.
- Interaction. [Reference and differences](retro-q08-probes.md). X11 Simulate → Place Probe, Sources & probes, F9, trace context menu and Show on schematic, individual DC tag targets, pass selection, hide and restore. Unexercised alternative entries and other desktop platforms remain unverified.

### Q09 · Upgrade, archive and notification controls · 2026-12-22

- Design result. [Reconciliation](../verification/retro-q09-exit.md). Tagged fixtures, four published example copies and both current examples retained expected ERC, DRC and ECO through two saves. Offline simulation survived upgrade. [Register](../plans/deferred-capabilities.md) DC-139 records the outside-pad reporting gap.
- Interaction. [Distribution contract](retro-q09-exit.md). Linux X11 packaged Power IO F9 → sample 30 → Phase → Show on schematic → tag return. Recovered from missing runtime. Copperfold-specific archive and notification controls exercised offline. No native Windows or macOS run or external notification.

### T01 · SIM-001–003 model links and assignment · 2026-12-22

- Design result. [Linux evidence](../verification/retro-t01-assets.md). ZIP/folder association, saved source integrity, unconnected placement, signed DC reference, offline reuse, fit and partial assignment controls.
- Interaction. [Reference and scope](retro-t01-assets.md). X11 Components import, preview save, placement, Properties → Edit Model, From part, file chooser and From file, manual A/K correction, verification and F9. Untested alternative entries and other platforms remain unverified.

### T02 · SIM-001–004 repeated analog drivers · 2026-12-22

- Design result. [Linux measurements](../verification/retro-t02-drivers.md). Separate and shared terminal currents, relay response, complex differential voltage, model parameter scope, malformed expressions and floating-domain recovery checked on synthetic copies.
- Interaction. [Public controls and differences](retro-t02-drivers.md). X11 Simulation Dashboard → Models, channel addition and removal, invalid edit recovery, save and reopen, Sources & probes, Run, F9 and cursor. Ordered differential selectors and independent channel assignments. Graphical differential placement, alternate paths and other platforms unverified.

### T03 · SIM-005 parameter studies and limits · 2026-12-22

- Design result. [Linux evidence](../verification/retro-t03-sweeps.md). Verified varied response, negative sources, signed end points, individual and combined limits, deterministic replay and recovery on Power IO and a synthetic driver. CLI and MCP compared complete pass results.
- Interaction. [Public controls and substitutions](retro-t03-sweeps.md). X11 Sources & probes, Run, F9, Results, pass picker, First failure, Wave, Edit, Delete, name and plot context actions, recovery, waveform persistence, resize and scrolling, shared cursor and marker return. Alternate entries and native Windows/macOS unverified. Dashboard strips remain an alternative to SimData documents.

### T04 · SIM-001–005 mixed-signal stimulus · 2026-12-22

- Design result. [Linux evidence](../verification/retro-t04-logic.md). Five staggered relays, drive renumbering, separate body and tied MOS, JFET, loaded logic, clock and current controls. DC-136 verified on repeated edits, solver loads and saved dependencies.
- Interaction. [Reference and substitutions](retro-t04-logic.md). X11 dashboard edited a bus, recovered from bad width, protected a selected current, removed and remapped a preceding bus, checked five saved traces and loaded a discrete model with explicit body copy. Other platforms and unexercised alternate actions remain unverified.

### T05 · COL-001–003 and MFG-004 project version control · 2026-12-22

- Design result. [Linux evidence](../verification/retro-t05-git.md). Verified scoped history, restore and backup, protected confirmations, conflict stage choices, local push and pull, TP40 and 17 physical mappings, empty ECO and extracted r1 sources and fabrication outputs.
- Interaction. [Public controls and substitutions](retro-t05-git.md). X11 Projects, document context and Project menu, Commit, Show History, Restore, Undo/Redo, Save All, recovery, F5, branch creation and switching, Push cancellation and confirmation, Fetch, Pull, conflict choices, tag and folder release. Unexercised alternates and other platforms remain unverified. Whole-project scope and local branch UI remain alternatives.

### T06 · LAY-005, RUL-001/004/005 and MFG-005 readiness · 2026-12-22

- Design result. [Linux evidence](../verification/retro-t06-readiness.md). Five KiCad Gerber comparisons, selective diagonal contact, NC persistence, exact contact and Undo regression. Verified three to two groups, historical restore, recovery, blocked partial release and 40 connected terminals in the clean package.
- Interaction. [Reference and substitutions](retro-t06-readiness.md). X11 Polygon Manager fixed angle and undo/redo, Projects validation, Messages navigation, Tools → Design Rule Check, duplicate via cleanup, Ctrl+W completion, Git history and tagged release. Alternate commands, all online timings and other platforms remain unverified.

### T07 · CMP-002, CMP-007 and CMP-008 component authoring · 2026-12-22

- Design result. [Linux evidence](../verification/retro-t07-authoring.md). Checked linked pin and pad identities, ECO mapping, both mounting faces, drill and copper, portable copy, stale save and asymmetric SPICE results. Prior reader opened new libraries.
- Interaction. [Reference and differences](retro-t07-authoring.md). X11 File → New → Component, pin and pad placement with Tab and Resume, invalid mapping feedback, Undo, Make a copy, rotated placement, ECO and exact pad editing at low zoom. Unlisted alternates and other platforms remain unverified.

### T08 · MEC-001–004 and IO-004 mechanical assembly · 2026-12-22

- Design result. [Linux checks](../verification/retro-t08-mechanical.md). Independent STEP readback, KiCad XY comparison, removable provider sources, output population, shared model edits, restored originals, protected export and 4 to 6 mm opposing faces after repositioning. Bounds screening and mesh distance do not certify enclosure fit.
- Interaction. [Reference and substitutions](retro-t08-mechanical.md). X11 PCB → 3, 3D Body, Checks, Ctrl+Z/Y, Reports → Measure 3D Objects, Ctrl+Enter, Q, Ctrl+C, Shift+C, Messages, vertex measurement, hide bodies, viewer and File exports. See evidence for remaining gaps and unverified alternates.

### T09 · MEC-002 3D navigation · 2026-12-22

- Design result. [Linux evidence](../verification/retro-t09-views.md). 194 synthetic component solids, both faces. Camera-only changes reused buffers. Resize rebuilt targets and moving C3 refreshed picks. Verified two pan scales, GPU path on software Vulkan and separate CPU raster fallback.
- Interaction. [Reference and differences](retro-t09-views.md). X11 Shift sphere axes and rim, physical keypad and main row, Ctrl+F, View menu zoom and fit, L, Ctrl+D, View → Panels, Preferences restart, normal and transferred mode switches. Transfer normalizes to top for 2D. Physical GPU, other platforms and unlisted paths unverified.

## T10 board artwork

- Design result. LAY-021 and IO-001. [Linux checks](../verification/retro-t10-artwork.md). Reopened two-face artwork after source removal. Compared independent source plots across six films. Resized copper and its aligned mask copy have equal plotted areas with no paste. Native reference font shapes differ.
- Interaction. [Placement, unions and import references, 2026-12-22](retro-t10-artwork.md). Linux X11 Import Wizard, PCB and 3D inspection, P then H, pointer and Return corners, picker, preview and cancel, Unions → Resize Union, drag and double-click, Copy to layer. Fixed unions and explicit overlay/mask choices. Unlisted paths and other platforms unverified.

## T11 rule inventory and recovery

- Design result. RUL-004, RUL-005. [Synthetic controls and independent CAM measurements](../verification/retro-t11-coverage.md). One isolated wire, one added mask collision. Confirmed severity and owner identities across interfaces. Preview minimum on the sampled top layer was 0.302 mm. Check [inventory](rule-coverage.md) for actual coverage, mode differences and disabled checks.
- Interaction. [Public references and acceptance](retro-t11-coverage.md), 2026-12-22 Linux X11. Project menu, Projects toolbar and context, Error Reporting, Connection Matrix inspection, Messages finding and object, Delete, stale state, rerun and Undo. Tools → Design Rule Check, Manufacturing checkboxes and batch, locate, move opening, Messages rerun and save. Other platforms and alternate paths beyond the linked checks unverified.

## T12 local packaging and upgrade

- Design. [Historical and current examples](../verification/retro-t12-exit.md). Two-save compatibility, retained TP3 attachments, STEP source removal and ten identical job files from desktop, CLI and MCP at one revision. Corrected package contains vendored windowing notices.
- Interaction. Linux X11, 2026-12-22. Extracted local candidate, F9, AC sample, 3D orbit and projection, connected pad drag, cancel close, Undo, repeat and save at close. Opened fabrication job from Projects, generated content. [Original walkthrough](../releases/0.3.0.md). No native Windows or macOS run. Packaging is specific to Copperfold.

## 2026-12-22 · U01 supply connections

[Altium connectivity, preferences and editing sources](retro-u01-power.md) checked 2026-12-22 · [Linux evidence and limitations](../verification/retro-u01-power.md).

- Design result. On an isolated Power IO U1, saved and recompiled three separate pin groups +5V, GND and +3V3. Safe legacy conversion survived reopen. Unsafe VCC/vcc split refused in desktop and MCP. Flags are a KiCad extension.
- Interaction. Linux X11. Main and context Place → Power Port, Active Bar presets, Tab and resume, click, Enter, repeated placement, Ctrl+W, glyph drag, Ctrl detachment, inline cancel, Properties, spelling feedback and Undo exercised. Alternate preference combinations, Alt and other platforms remain unverified.

## 2026-12-22 · U02 schematic captions

[Public parameter, shortcut and selection sources](retro-u02-captions.md) checked 2026-12-22 · [Evidence](../verification/retro-u02-captions.md).

- Design result. Four references moved as a group on Power IO, saved with original pin groups. A legacy mirrored instance retained upright text. Applied 142 mm, 4500 mil, 90° and verified the PDF center and rotation. Six independent MCP placements reset, undid and reopened. Locked designator renames refused.
- Interaction. Linux X11. Active Bar Values Ctrl+A selected 17. Checked box directions, Ctrl+Shift free drag, Space, delayed click, Escape, Enter, double-click Properties, mixed units, invalid input, reset, nudge, page zoom, Undo and Redo. Delete and Cut after a tab switch preserved the filtered component. Generic group Move menus unavailable, F2 and exhaustive pixel comparison unverified.

## 2026-12-22 · U03 connected sections

[Altium sources and decisions](retro-u03-connected.md) checked 2026-12-22 · [Linux evidence](../verification/retro-u03-connected.md).

- Design result. Moved 12 child objects via a port. Reopened all four ports at the common delta and compared root coordinates, compiled pins and board bytes. Separate same-name T exercise confirmed one bridge when lifted, no bridge sliding and blocked physical merger. MCP rejected cross-sheet, locked, stale and unsupported transforms.
- Interaction. Linux X11 S and X selection menus, Active Bar Move offset, Shift-box, G/Shift+G, Ctrl+Space, Escape, Ctrl+A port pickup and Ctrl+S. Baseline showed red conflict on both circuits and recovery by retreat. Unverified variants are recorded separately.

## 2026-12-22 · U04 appearance and forward net colors

[Public sources and design decisions](retro-u04-styles.md) · [Linux X11 evidence](../verification/retro-u04-styles.md).

- Design result. Two Power IO nets transferred with unchanged board geometry, ERC, DRC, BOM, Gerbers and drill files. KiCad background recovery and inferred frame normalization touched separate graphics. Reopened without additional proposed fills.
- Interaction. View → Set Net Colors, repeated pickup, Escape, F5, hidden prompt, Project Options comparison and generation combinations, Design → Update PCB Document, Validate, Execute, Save All and reopen. Tools recovery with ZIP and directory paths. Normalization preview and filtered selection warning, apply, Undo and Redo. Per-net visibility and reverse transfer remain open.

## 2026-12-22 · U05 wire intervals and hierarchical ports

W03, SCH-002, SCH-012, SCH-018 and hierarchy. [Contract and dated public references](retro-u05-wires.md) · [Linux checks](../verification/retro-u05-wires.md).

- Design result. Tutorial R1.2 to Q1.1 and R3.2 to Q1.3, selected wire returned from U to straight, T interval deletion stopped at the junction. Undo restored reopened wire IDs and geometry. MCP exercised both segment commands and all five port choices.
- Interaction. Ctrl+W, Space, click and Enter for successive connections, mode cycling, Tab, Resume, blocked Auto Wire recovery, Esc, right-click vertex, segment sub-selection, Shift extension, Delete, Undo, IO_OUT resize and rotation during drag. See R06 for earlier placement entries. Other menu paths, held Insert/Delete and every transform combination were not independently exercised on this build. SCH-012 remains limited to physical run selection. DC-052–054, 057, 182 and 187–188 remain open. U07 verified DC-189.

## 2026-12-22 · U06 offline generic components

CMP-011 · [Dated Altium references and scope](retro-u06-generics.md) · [Linux evidence](../verification/retro-u06-generics.md).

- Design result. Checked all supported combinations by real MCP preview, placement, save and reopen. Synthetic resistor offers, separate order and rating rows in ordinary and variant BOM, passive deck edit and rejected routed package change followed by compatible ECO. Managed template and supplier comparisons remain DC-158, DC-191 and DC-039.
- Interaction. P P, Components search, configure axial resistor, rotate, repeat, cancel, Properties review, linked save, invalidate via value edit, Undo and Validate Project, double-click to cross-probe. Also verified tile Place, Tab designator edit, repeat, right-click, wire insertion, spaced engineering values and repeated catalog placement after reopen. Local templates and reviewed status differ from Workspace replacement. No licensed comparison.

## 2026-12-22 · U07 schematic symbol modes

[Contract and dated public sources](retro-u07-artwork.md) · [Linux evidence](../verification/retro-u07-artwork.md) · SCH-017 and SCH-020.

- Design result. Compared 60 pairs of alternate previews for electrical identity, inspected 32 printed parts and measured clearance at R1, R3 and Q1. Compared desktop and unattended output. Verified per-instance override after Undo, Redo and fresh open.
- Interaction. P P and direct Place, Tab, resume and repeat, double-click and context Properties, profile preference, direct PDF export, zoom, drag and Undo. Generic alternate modes and profile default are Copperfold extensions. DC-192 and DC-193 retain alternate authoring and multipart presentation.

## 2026-12-22 · U08 manual footprint arrays

[Contract and dated public sources](retro-u08-arrays.md) · [Linux evidence](../verification/retro-u08-arrays.md) · CMP-012.

- Design. By-column 2×5, integer coordinates, bank edits, missing sites, ring rotation refusal, orientation on reordered pins, raw footprint history, native reopen and ECO. Checked actual copper and legend on both sides with slots and a separate non-plated bore. Stock package artwork and guided bodies continue in U09.
- Interaction. Components → Pin header → Footprint Wizard, count and pitch, pad highlight, invalid pattern recovery, review, placement and Properties → Configure Generic. Copperfold uses an integrated metric editor. General replication, standalone wizard and oblique lands remain DC-194–196. No licensed comparison.

## 2026-12-22 · U09 guided packages and mechanical artwork

[Contract and dated public sources](retro-u09-guides.md) · [Linux evidence](../verification/retro-u09-guides.md) · CMP-013.

- Design. Ten guide recipes, original 61 stock fingerprints, polarity and reordered terminals, assembly SVG on both faces, fabrication separation and KiCad mechanical paths. RC3 stock Row2 reopened with identical six files and empty ECO.
- Interaction. Components → Footprint Wizard → Pattern. X11 radial conflict and correction, header 24-column preview, 5×2, no silk → restore gap, review and place, Esc, Save All, Configure Generic and cancel. Browser comparison and stdio mapping. Other families exercised through generation and automation. Standalone routes, more patterns and reports tracked in DC-195, DC-197–199.

## 2026-12-22 · U10 offline RC tutorial and atlas

[Local packaging contract](retro-u10-exit.md) · [Linux release and compatibility evidence](../verification/retro-u10-exit.md). Copperfold-specific.

- Design. Bundled solver and CLI agreed at 1 kHz, manufacturing export ran and 26 copied examples retained their check summaries after two saves. All 62 footprint diagrams present in printed Atlas.
- Interaction. Extracted package with spaces in path, F9 → OUT [V] → sample 30, board tab, Components → nand → Mode → Cancel. Unchanged files on close. Browser checked search, size, links and Customize. Other OS runtimes unverified.

## 2026-12-22 · V01 connected leads

SCH-002 and SCH-004 · [Checks and public references](retro-v01-leads.md) · [Review and Linux evidence](../verification/retro-v01-leads.md).

**Design result.** On disposable hierarchical Power IO, port and component edits retained eight groups and 35 pins. Both Bus Demo forms retained four named pairs and empty ECO on reopen. Checked straightening, separate lead lanes, diagonal and direct contacts, labels at free seams and fixed-end edits. Independent stdio used Coordinate targets on both axes, stale rejection and Undo.

**Interaction.** Linux X11, Always Drag off. Active Bar Move → Drag and Edit → Move → Drag picked up IO_IN, U2 or J2 and a whole member away from its label. Verified missed pickup, cancellation, positive preview, blocked contact, Undo, Redo and save. A 1.27 mm grid allowed an exact pitch collision. At 0.5 mm the near miss could look identical (DC-201). Direct selection and handle alternatives also covered by U03 and U05. No live Altium, native Windows or macOS verification.

## 2026-12-22 · V02 indexed buses

SCH-004, W03-04 · [Design and public reference](retro-v02-buses.md) · [Evidence](../verification/retro-v02-buses.md).

**Design result.** Synchronized Receiver to parent, generated four scalar nets by ECO, routed all four, revised the trunk and reopened with the correct named pin pairs, clean ERC and DRC and empty ECO. Checked bad ranges and wrong object types, entry and branch editing, KiCad width and RGB with reported substitutions, and stdio split behavior.

**Interaction.** Linux X11 on Bus Demo and Receiver copies. Main menu, context, wiring long press, Tab, Shift+Space, Enter, Insert and Delete, endpoint and entry pickup, Ctrl+Space, X/Y, Break Wire, Undo and Redo. Applied and cleared bus colors, F5 and Alt+click across sheets. Full blank-sheet hand drawing and all alternate preference combinations unverified. See DC-186, DC-202 and DC-203.

## 2026-12-22 · V03 interactive routing

LAY-004, W08-08–12 · [Design and public sources](retro-v03-routing.md) · [Evidence](../verification/retro-v03-routing.md).

**Design result.** Power IO copies. Preserved 0.75 mm VIN12 under narrower bypass and replaced equal-width copper. Checked widths through mixed legs, locks, push and via controls, stale revision, Undo, native reopen and DRC. Verified 0.50/0.25 Top to 0.30 Bottom with one 0.80/0.40 via. Independent CAM readback within 0.001 mm. Four-layer KiCad import retained segment, arc and blind via locks.

**Interaction.** Linux X11. Ctrl+W, connection-line pickup, 9, 7, Ctrl+click, Shift+Space four times for Any Angle, Shift+W/V, keypad *, Shift+D, Backspace, Esc, PCB → Nets double-click, Preferences and lock drag cancellation, unlock, retry. See W08 for earlier menu, alternate target and via push checks. Full alternate combinations unverified this pass. DC-204 and DC-205 track adjacent work.

## 2026-12-22 · V04 cleanup and antenna checks

RUL-004, LAY-004, LAY-017, LAY-022, W08-13–15 and W09-01 · [Contract and sources](retro-v04-cleanup.md) · [Evidence](../verification/retro-v04-cleanup.md).

**Design result.** Routed Power IO and four-layer Dual copies. Open arc plus track measured across both after import and reopen. Batch exclusions retained raw findings. Faulty output contained the error in drc.json and release preparation refused. Verified trimmed rejoin, duplicate net and via scopes, selective unroute, lock handling, Undo and native readback.

**Interaction.** Linux X11. Tools → Design Rule Check → Manufacturing → Net Antennae, Messages double-click, Delete and Connection. Ctrl+W, Tab, Remove Net Antennas, Shift+D twice and rejoin, two undos. Design → Netlist → Clean Single Nets and Enter, blank-click chooser, Escape, ambiguous text, ? and exact net. Route → Review Duplicate Vias and Un-Route All with both lock choices. See evidence for earlier and repeated entries. Room actions, online antenna checking, report navigation, broader trimming and per-net tolerances remain separate (DC-090, DC-098, DC-207–209).

### ENV-002 · Linux backend qualification · 2026-12-22

[Acceptance and dated reference](../verification/linux-desktop.md) · [DW5](retro-03-windows.md). Design result on disposable Power IO passed ownership, DRC, save and restart on X11 and native KWin Wayland. Interaction check on preview copies passed X11 detach and return. Native Wayland detached without a moving preview and missed exposed return targets. Merge All recovered the user session. DC-253 open. Earlier X11 coverage stands.

### ENV-002 · DC-253 return gesture · 2026-12-22

[Contract and public references](document-docking.md) · [Evidence](../verification/document-docking.md) · [Decision](../adr/0147-document-drop.md)

| Check | Desktop result | Limits |
| --- | --- | --- |
| Design | Power IO, KWin X11 and native Wayland. Dirty schematic rejoined the PCB window, Undo restored TP1 and original documents matched. Same-name group handoff selected Multi. | No cross-process transfer. |
| Interaction | Unified icon and filename, in-flight cue, cancel, return over empty and occupied main, split transfer and reorder. Preview dismissal and name tooltip, Open In New Window and Merge All exercised on Wayland. | Native Wayland may withhold receiver feedback until release. Physical mixed displays, Windows and macOS pending. |

### Visual conformance · 2026-12-22

[Exercise, platforms, references and limits](../verification/visual.md) · separate from functional parity.

| ID | Design result | Interaction and recovery |
| --- | --- | --- |
| [V1a](visual-v1.md) | Existing content and selection retained | Compact charcoal styling and blue selection inspected on Linux, light palette unit checked |
| V1b | Style persists outside design | X11 Lines and Dots, Apply, Escape, Cancel and restart |
| V1c | Independent pitch preserved as snap changes | X11 split, G and Shift+G, Wayland page zoom |
| V1d | Hidden grid reopened independently of child | Wayland menu, Properties and shortcut, Linux desktop smoke with test compositor caveat |
| [V2a–b](visual-v2.md) | Document edit survived group close and reopen | Linux X11 and Wayland focus, dropdown and tabs. X11 Float, maximize, Dock and reorder. Wayland popup pin and submenu |
| V2c–d | Search and panel arrangement left design files intact | X11 and Wayland clear and focus transfer. Narrow caption and overflow via focused tests |
| [V3a–c](visual-v3.md) | Two-sheet Power IO child, board, libraries and project retained identities | X11 open and modified indicators and clean Git distinguished, Wayland inactive project Options switched to correct owner |
| V3d–e | Grid edit saved and reopened on its own sheet | X11 tree, tab and File icons, collapsed parent restored after search. Wayland empty project, context add, startup File → New and cancel |
| [V4a–c](visual-v4.md) | Occupied destination unchanged, starter produced sheet and board | X11 startup and local template selected, Wayland File → New → Project and Escape with dirty sheet retained |
| V4d–e | Empty project acquired logic.edasch and reopened with correct membership | X11 red empty folder, context Add New, first Ctrl+S cancel and retry. Hosted creation outside scope |
| [V5a, D2–4](visual-v5.md) | Moved schematic changed and reopened. Independent wire survived save, sibling unchanged | KWin X11 and Wayland Quick Access history and chooser cancel, Active Bar held and secondary menus, Xvfb narrow overflow |
| V5b–d, D1 | Four split directions, stack, Merge All and named layout restored. No duplicate view on offset return | KWin X11 receiving cue and Wayland source-edge fallback, Escape retained dirty inactive sheet. Automatic workspace restore, physical multi-monitor and mixed-owner transfers not freshly exercised |
| [V6a–b](visual-v6.md) | Two dirty pages, scoped reset, Apply then Cancel retained saved setting only. Fake partial-provider recovery | KWin X11 and Wayland gear, search and separate T then P recall. No live provider operation |
| V6c–d | Portrait and title persisted after Undo, Redo and reopen. Sibling hash unchanged | F11, border double-click, J1 and blank canvas, controls compared with REF-05. Alternate context and Panels routes not all replayed |
| [V7a, D2–3](visual-v7.md) | Offline R2 through R5 retained 20 kΩ after Save All and explicit reopen | KWin X11 and Wayland Components negative search and Clear, single row drag and double-click repeat. Synthetic public result identity and Enter |
| V7b–d, D1 | Two offline rows, one surface mount, removal restored two. Supplier choice distinguished from independent search | Both hosts View → Panels, pin, source, filter, Details and minimum-width layout. Xvfb owner change and close. Live provider, floating and managed alternatives unverified |
| [V8a–c](visual-v8.md) | Disposable hierarchical Power IO and original design bytes unchanged after undo. Startup failure and interruption checked separately | Opt-in Xvfb checks for distinct panels, two-axis grid, tab feedback, recovery, creation and settings. [Replay instructions](../verification/linux-desktop.md#opt-in-desktop-appearance-replay) and [Wayland counterpart](../verification/visual.md#v8-manual-counterpart) |

### 2026-12-22 · W01 physical variants

[Contract, public sources](retro-w01-physical.md) · [review, builds, exercises and differences](../verification/retro-w01-physical.md). Linux X11 and native Wayland.

| Task | Result check | Interaction check |
| --- | --- | --- |
| W01a | Two 470uF 25 V parts placed. True physical name in Tab and Project Components. | Components via P,P, Place, sheet menu, Active Bar and Panels. Tile, edit, Tab, resume, rotate, mirror, repeat and escape. Flyout and menu stacking retested at 950 × 700 on X11. |
| W01b | Generic tests cover family roundtrip, mapped marks, contact limits, QFN EP paste and old artwork. Connected radial CAM independently parsed. | Radial nominal pitch, polarity and drill preview exercised. Other family artwork checked by geometry tests, individual desktop variants unverified. |
| W01c | Six density examples, rejection, frozen override, reset and reviewed CAM transfer tested. | Local dimension table and calculation dropdown exercised. Each density combination unverified on desktop. |
| W01d | Reviewed reversal, stale refusal, pitch correction, connected sibling, BOM, board and restart checks. | Properties and Part Actions → Configure Generic, cancel and recheck, ECO validation, execution, undo, redo and save. Local recipe differs from PCB library wizard. |

### 2026-12-22 · W02 generated bodies

[Contract and dated references](retro-w02-bodies.md) · [builds and exercises](../verification/retro-w02-bodies.md). Linux KWin X11 and native Wayland.

| Task | Result | Interaction |
| --- | --- | --- |
| W02a | Bounds and references track the active model. Invalid through leads suppress export. | P,P → electro, toggle model, 2D, 3D, Top, Front, ISO, rotate. Local dark inline preview. Narrow sizing and invalid recovery retested on X11. |
| W02b | Open Cascade read 18 distinct presets and standalone desktop exports. Retry preserved occupied file. Disposable KiCad model import retained STEP. | Native save, cancel and retry. PCB 3D → Components search, filter, J72 → 3D Body → Save STEP. See DC-255 for focus uncertainty. |
| W02c | Three-terminal body-only change preserved lands. Verified bottom assembly, overrides, ECO, undo/redo and reopening. | Reopened via PCB 3D, selected generated body and inspected local export. Override transitions covered by tests, full manual override cycle unverified here. |

### 2026-12-22 · W03 project footprint batches

[Procedure and public sources](retro-w03-batches.md) · [review and reproducible evidence](../verification/retro-w03-batches.md) · CMP-009. Linux, separate KWin X11 and native Wayland.

| Task | Result | Interaction |
| --- | --- | --- |
| W03a | Same-name input paths distinguished. Mixed valid/invalid UTF-8 intake added nothing. | Tools → Footprints Batch Generator. X11 list drop, rejection outside list. Wayland native Add Files twice, external drop unavailable (DC-263). Template help and Escape both. |
| W03b | Quoted cell preserved after correcting CSV 2 record 3. Reloaded both saved CSVs against reopened projects. | Both selected the bad record directly in raw mode. X11 also tested multiline header/row navigation, duplicate, delete, cancel and 950 × 700 sizing. |
| W03c | 15 stable IDs across 11 templates, bounded malformed and density expansion, stale rejection and unchanged all-existing history via MCP. No new KiCad entity. | Both Preview, Generate, Undo, Redo, Save All, restart and Project variants selection. Synchronous Generate has no Stop once committed. External library, model and report work remains DC-197, DC-199 and DC-256–262. |

### W04 · ActiveBOM sourcing · 2026-12-22

[CMP-003 contract](retro-w04-solutions.md) · [review and tutorial](../verification/retro-w04-solutions.md). KWin X11 and native Wayland with routed Power IO.

| Task | Result | Interaction |
| --- | --- | --- |
| W04a | R1 selected, wrong-value search result flagged. Cancelling left the order intact. | Both Project temporary review and project context creation, R1 context Supplier Links, Panels → Manufacturer Part Search → offline offer → Add Supplier Link. Also BC547C by Enter. File, + Create and Library Updates not replayed here. |
| W04b | Preferred A-1 withdrawn, B-2 persisted after library-only save. Forced stale B-2 blocked order CSV through MCP. DNP suspended it and refitting rechecked. | Both Approve, Prefer, Withdraw, Ctrl+Z, Ctrl+Y, confirm library save and close via tab. X11 independent stale draft recovery. Local approval and Prefer substitute for star ranking. |
| W04c | Five required, 12 ordered, USD 0.600000. All 17 fitted rows in filtered desktop CSV matched reopened MCP bytes. Changed SKU, source and price retained approval. | Both Export order review → cancel then retry with native chooser. Local cards, readable checks and manual refresh. Broader goals DC-038, DC-102 and DC-264–272 remain open. |

### 2026-12-22 · W05 portable revisions

[CMP-008 contract](retro-w05-revisions.md) · [tutorial, review and limitations](../verification/retro-w05-revisions.md). Linux X11 and native Wayland.

| Task | Result | Interaction |
| --- | --- | --- |
| W05a | Both published r2 with expected parent, reusable candidate only. Saved file alone left basis unchanged. | Properties → Configure Generic → Save new revision, native GTK chooser on both. Team publication DC-038/DC-191. |
| W05b | Two repeated instances retained r1 independently after save/reopen. | Both P P, directory refresh, row context Place and drag review, Tab, Resume, rotate, flip, repeat and right-click. X11 independent Enter and double-click. |
| W05c | C72 alone reached r2. Bound MCP rejected target changes. Attached track blocked incompatible ECO until removed. | Both Properties → Configure Generic → Open revision → comparison and Apply. Local proposed preview and parameter deltas. Archive drill-down DC-273. |

### 2026-12-22 · W06 manufacturer drawing evidence

[CMP-013 and CMP-008 contract](retro-w06-drawings.md) · [drawing review](../verification/retro-w06-drawings.md). KWin X11 and native Wayland.

| Task | Result | Interaction |
| --- | --- | --- |
| W06a | Preview did not mutate the project. Preset change invalidated Use and retained input. | Both Properties → Configure Generic → Review datasheet dimensions, Preview, selected bad row, corrected, changed preset, re-previewed and used in draft. |
| W06b | MCP checked four units, precision, limits, missing target, invalid rows and eight calculated lands. | Both desktop radial cases used mm. SOIC adaptation used MCP. Inline fields and subsequent preview substitute for wizard pages. |
| W06c | Reopened diameter Manual, height citation unconfirmed and intact, original revision basis preserved. Fresh MCP transfer required new approval and successor ECO. | Both changed one mapped dimension, inspected local source, applied, undid, redid and saved. Transfer and order comparison through MCP. |

### 2026-12-22 · W07 project library synchronization

CMP-004–006 · [Scope, selected updates and instance wizard](retro-w07-updates.md) · [Altium sources A–G, independent reviews and replay](../verification/retro-w07-updates.md). Both = KWin X11 and native Wayland. Local revisions and transactional validation substitute for provider and library ECO. See [DC-038, 103, 274–276](../plans/deferred-capabilities.md).

| ID | Design outcome | Interaction check |
| --- | --- | --- |
| W07a | Selected C72 excluded C73. Whole project identified three logical capacitors including one shared by two channels. | Both Tools routes, Browse, Enter, invalid path correction and sheet All Off. Independent X11 scope and compact checks. No dedicated shortcut established. |
| W07b | C72 and C74 retained 25 V while C73 took 35 V. Explicit same-revision recovery reset 330 µF to 470 µF without advancing. | Both Next, filtered list, Keep, hidden count, direct Finish, review rows, Escape and Done. Independent X11 Back and stale review. Compact Wayland untested. |
| W07c | Fresh read of saved copies, MCP undo/redo and rejection of swapped plans. Separate ECO blocked attached track. | Both Apply Changes, Review PCB ECO and ActiveBOM. Use Close before Save All in temporary order view. See replay for visual differences. |

### 2026-12-22 · W08 device replacement

CMP-007 · [Accepted comparison](retro-w08-replace.md) and [REF-15 public sources, desktop and independent evidence](../verification/retro-w08-replace.md). Both = KWin X11 and native Wayland. See [DC-277–280](../plans/deferred-capabilities.md) for unsupported substitution, pin authoring, acquisition and saved simulation setup reconciliation.

| ID | Design outcome | Interaction check |
| --- | --- | --- |
| W08a | Selected 0805 with 1k and 100 mW filters. Cleared requirements on the destination, preserved peer data. Grouped C74 exposed both occurrences. | Both Properties ellipsis, double-click generic Replace, alternate body context, Item Manager manual choice, ActiveBOM cell Operations → Change. Empty search disabled OK. Independent compact X11. |
| W08b | Duplicate target rejected. Swapped R1 rotated 180° to 0° preserving terminal nets, wiring and instance. Reversed the change on reopened copies. | Both dropdown corrections, Finish, two at-risk tracks, Apply and Done. Direct pin editing and independent model mapping remain distinct. |
| W08c | ECO showed existing R72 plus footprint and regroup. Four unchanged tracks. Known stale RLC assignment blocked through remote edit, Undo restored sweep and Redo blocked it again. | Both Review PCB ECO, Close, ActiveBOM Escape, Ctrl+Z/Y, Save All, F9. Wayland Alt+Tab returned to dashboard. CLI and MCP covered separately. |

### 2026-12-22 · W09 · 0.6.0 reconciliation

[Contract and source boundary](retro-w09-exit.md) · [Results and limitations](../verification/retro-w09-exit.md). W01–08 cover Altium references. Local distribution checks have no Altium equivalent.

| Task | Design and saved result | Interaction and recovery |
| --- | --- | --- |
| W09a | All 20 commits and 121 paths accounted for. Thirteen disposable projects retained geometry and findings. | Extracted Linux MCP with raw UTF-8, reviewed changes and fresh sessions. Windows runtime unverified. |
| W09b | Reopened r2 C4 at 35 V with pending ECO. Candidate required local approval. | Extracted X11 and Wayland, P P through ActiveBOM and library reuse. Cancelled changed draft and repeated unchanged. Initial voltage entry differed. R1 context chooser on both. |
| W09c | Offline and Pages Atlas matched native examples. Invalid bank and shape edits blocked export. | Chrome mobile and desktop widths, keyboard, warning, correction, history filters and links. Local generation only. |

### 2026-12-22 · X01 · Physical by net and layer

[Public references and tutorial adaptation](retro-x01-width.md) · [Independent comparison and acceptance](../verification/retro-x01-width.md) · RUL-002/004/005. Disposable routed Power IO, X11 and native Wayland. Alternate commands and untested paths are listed in the review.

| Task | Design result | Interaction and recovery |
| --- | --- | --- |
| X01a | Managed and legacy copies kept distinct flows. Filtered Ctrl-selection persisted GND and VIN12. | Design → Constraint Manager, Physical or Physical by Net, search, clear, custom-only, Ctrl+Q, class context. |
| X01b | Local Top only. Bottom independent. Preferred 292 stored, 360 effective, parent 420 followed. | Upper selection, lower layer entry, Applicable Rules and return. Painted markers and live values on both. X11 narrow reflow. |
| X01c | Disabled and shared sources, unknown KiCad exclusion, second net and reopen checked. Conflict and syntax errors blocked applying. | +, units, Enter, Escape, primary drag, right and middle guards, Ctrl+C/V, remove, undo/redo. DC-068 and 222 remain open. |
| X01d | 360 µm yielded two narrower tracks. Reset, save, reopen and rerun clean without geometry change. | Ctrl+S or Apply PCB Rules, Save All, Tools → Design Rule Check, filter, double-click, Edit Rule, repair and rerun. DC-281–282 open. |

### 2026-12-22 · X02 · Pin pairs and source repair

[Reference and capture tutorial](retro-x02-sources.md) · [Independent review and replay](../verification/retro-x02-sources.md) · RUL-001. X11 and native Wayland. DC-063, 066, 067 and 283 remain separate.

| Task | Design result | Interaction and recovery |
| --- | --- | --- |
| X02a | Seven Passive × Passive warnings reopened. Stale, unsorted and inherit checks via MCP, 77 matrix keys. | Project Options via menu, context and Projects gear. Hover, cycle, selected and bulk commands, cancel, OK, undo/redo. |
| X02b | Three-capacitor GND wire deletion, seven results, Undo and reopen clean. Repeated receiver pin details stable and scoped. | Root Validate, menu, Panels → Messages, warning hover, double-click, Ctrl+Shift+F3/F4 on filtered and stale results. Optional dimming unverified. |
| X02c | Removed out-of-bounds label on child, reopened clean. Repeated duplicate names, scalar tap, source graph and shared package controls. | Located from parent by double-click and Next. Deleted on child, checked stale guard and revalidated. Malformed graph cases engine only. |

### 2026-12-22 · X03 · Board integrity

[Public sources and scenario](retro-x03-integrity.md) · [Independent review and replay](../verification/retro-x03-integrity.md) · RUL-004–005. X11 and native Wayland on private fixtures. DC-209, 222 and 284–289 cover separate capabilities.

| ID | Design result | Interaction and limits |
| --- | --- | --- |
| X03a | One unassigned component pin added to 42 baseline findings. Same-layer extension contact and detached controls in engine. | Filter unco, double-click, Edit Rule, toggle, apply and rerun. No strict poor-contact analysis. |
| X03b | C2 bottom-only added a finding. Top-only restored nine. Compatibility capture had 35 outside pads and seven open nets. | Design → Rooms → Define Rooms, yellow issue before commit, edit from finding. C2.2 edge jump and context. Independent containment at zero. |
| X03c | Routed preview board exposed 45° junctions at 90°. Permitted layer guard rejected top before drawing. | Design → Constraint Manager, Save to PCB, Ctrl+W → top pad then bottom tab and through pad, Escape twice, Tools → Design Rule Check. No general copper contour check. |
| X03d | Assigned plane path length, actual contact and bent routes tested in engine. No assignment yielded no distance violation. | Enabled 2500 µm, closed without applying a change and confirmed on reopen. Plane routing gestures unverified. |
| X03e | Undo and redo invalidated prior list. 43 findings after reopen. MCP stale edit and 181° rejected. KiCad single 65° retained. | Apply PCB Rules on legacy fixture. Refresh cancelled on managed board. Dedicated tabs and value fields replace graphical editors. |

### 2026-12-22 · X04 · PCB violation review

[Reference and tutorial](retro-x04-waivers.md) · [Two reviews and detailed evidence](../verification/retro-x04-waivers.md) · RUL-004–005. Private X11 and native Wayland, same Rust candidate. DC-026, 098, 152, 207, 290 and 291 remain distinct.

| ID | Design check | Interaction check |
| --- | --- | --- |
| X04a | U1 six faults to zero. Scoped Electrical six active of seven. Stale report retained six with navigation disabled. | Tools, Report Options, Used On, testpoint exclusions, follow link, repair matrix and per-pad overrides, rerun. Create Violations off kept report and Messages available. |
| X04b | Filter unro, GND → +5V → GND on the compatibility copy. | T,D,R and Ctrl+Shift+F3/F4, right-click another row, reveal waived and step. |
| X04c | C2.1 retained active edge and waived open on one pad. | Shift+V, click away, empty and Tools entry, T,M, Panels → PCB Rules And Violations → Electrical and lower list details. |
| X04d | Individual decision 42→41 active, revoke 42, undo and rerun 41. | Wrong-row control, blocked background click, Escape, author, Tab, reason, Enter. Revoke from Details. |
| X04e | Raw six retained, 6/5 → 4/3 → 0/0 raw/active on repair. Undo, redo and reopen preserved local attribution. Orphan revocation persisted. | MCP single-key lifecycle and stale input. No mapping of external design-rule exclusions into waivers. |

### X05 · 2026-12-23 · [Source width contract and public references](retro-x05-widths.md) · [Evidence](../verification/retro-x05-widths.md)

Private KWin X11 and native Wayland, Power IO Preview. RUL-003 remains partial. Graphical directives DC-054, source layer overrides DC-292, sets DC-068, bulk DC-222 and reverse DC-071 remain open.

| ID | Design result | Interaction |
| --- | --- | --- |
| X05a | Explicit VIN12 held .50 as Power changed to .45. After removal and ECO, GND and VIN12 .45 on reopen. | Physical, Ctrl-select, class context menu, single member, red invalid interval, filter, reset, undo/redo, save. Compact diagram and checkbox list. |
| X05b | Legacy IO_IN remained selected between preferred and max. Board unchanged until ECO. | Source Rules table replaces placing directives. Set Net Width and Save Source Rules. |
| X05c | Two original .25 tracks unchanged. New .40 saved. No ECO on reopen. | Update and Import Changes, Check, Done, partial, refresh. Menu, Ctrl+W and Active Bar, 3, Shift+W, Escape and right-click. |
| X05d | Distinct IDs, stale execution refused, limits and Dual control. | Real stdio and CLI import. No fabricated source class. |

### X06 · 2026-12-23 · [Pair clearance and public references](retro-x06-spacing.md) · [Evidence](../verification/retro-x06-spacing.md)

KWin X11 and native Wayland, Power IO Preview copies. RUL-002/004 partial. DC-221 exercised, DC-222 and DC-293–295 remain.

| ID | Design result | Interaction |
| --- | --- | --- |
| X06a | Reopened only Pad/Pad 220 on managed and 250 scoped in legacy. | Clearance rule, +, Escape, invalid decimal, replacement, Save to PCB, Apply, pending removal and close. |
| X06b | Same winner in either direction, third-net control clean. | Context Applicable Binary Rules, track ↔ region, first and second owner. |
| X06c | Gap 500 failed at 501, passed at 500. Two pad findings repaired, four mask findings retained. Twelve independent Gerber controls. | Ctrl+W shading, Messages → Edit Rule, correct cell, rerun, undo/redo. |
| X06d | Dual Pad/Via 420 and front 380 preserved. Unsupported pair, mixed and fractional notices. | Disposable CLI import, native reopen, MCP policy and DRC. |

### X07 · Fabrication checks · 2026-12-23

[RUL-004 contract and public references](retro-x07-process.md) · [Review and limitations](../verification/retro-x07-process.md). Partial. KWin X11 and native Wayland.

| ID | Design result | Interaction |
| --- | --- | --- |
| X07a | Distinguish omitted checks from active results. | Tools → Design Rule Check, Batch Used On, report and Messages. |
| X07b | U1 four slivers to two to zero. R1 mask and paste restored. Standalone pad correction independently retested. | Select Object → pad → Properties → Mask Expansion, Apply, rerun and save. |
| X07c | TP2 surviving arms matched plotted copper. | T,D,R, Messages and violations panel on narrow client located Bottom relief. |
| X07d | Dual margins retained. Six shared direct and job layers matched after repair. | File → Fabrication Outputs → Gerber Files and Output Job F9. DC-296 plot precision remains. |

### X08 · Signal checks · 2026-12-23

[Public sources and limits](retro-x08-signals.md) · [Independent inventory and rehearsal](../verification/retro-x08-signals.md). RUL-004 and LAY-020 partial. KWin X11 and native Wayland.

| ID | Design result | Interaction |
| --- | --- | --- |
| X08a | Two +5V findings, zero after changing constraint, two after undo, zero after redo and reopen. | Constraint Manager → Routing Topology, Save to PCB, Messages, Ctrl+Z/Y. |
| X08b | 4.074011 mm per lane failed at 4073 and passed at 4075 µm. | Design → Differential Pairs Editor, apply, rerun and inspect. |
| X08c | ECO removal of pair exposed 37.748528 mm. Both directions failed 37 mm and cleared at 38. | Design → xSignals, Within correction, Reverse, preview, Apply. |
| X08d | Canceled draft preserved clean results. KiCad via budget retained and uncoupled rule warned. | T,D,R, double-click trace result, PCB panel → xSignals, narrow reopen. DC-240, 297 and 298 remain. |

### X09 · Packaged verification · 2026-12-23

[Contract](retro-x09-exit.md) · [Reference inventory, comparison and limitations](../verification/retro-x09-exit.md). RUL-005. Derived width repair based on the public board verification tutorial. Archive and dashboard are local.

| ID | Result | Interaction |
| --- | --- | --- |
| X09a | Reconciled 13 original commits and 77 paths. | Exercised linked controls. Reference rows and implemented diagnostics counted separately. |
| X09b | Reset restored 139 rule rows and 142 workflow rows independently. | Chrome desktop and narrow, local site and standalone. Real reset button input. |
| X09c | Two violations at 0.25 vs 0.36 mm. Reopened exact inherited settings, unchanged copper and zero raw findings. | Linux release archive X11 and native Wayland, Physical by Net → Applicable Rules, change Top only, run DRC, filter, double-click, Edit Rule, Remove Rule, apply and rerun. |

### Y01 · Duplicate and physical selection · 2026-12-23

[Reference inventory and contract](retro-y01-duplicate.md) · [Review and limits](../verification/retro-y01-duplicate.md). SCH-011/012 on KWin X11 and native Wayland.

| ID | Design result | Interaction |
| --- | --- | --- |
| Y01a | Two placements of R1/D2/LED_A and wire, eight new bindings, independent undo and redo. Two TP? copies in separate control. | Edit → Duplicate and Ctrl+R, Space, Tab and Resume, click, Enter, Escape. Ctrl+V returned to source pose. |
| Y01b | Ten-object +5V move reopened with empty ERC and ECO. IO_IN wire and local label distinct from four logical drawings. | S and Edit → Select → Physical Connection, Active Bar Select Connection, Shift+C, filtered refusal. |
| Y01c | Deleted wire raised four findings. Restored to zero with four checks omitted. | Validate PCB Project, Ctrl+Z, validate. Reduced menu and target miss. |
| Y01d | On both backends IO_OUT segment → PCB → schematic → Delete and Ctrl+R kept revision zero. Hierarchical parent and child each reopened with two TP? copies. | Partial selection cleared message on sheet change. Independent X11 MCP refresh also preserved 28 wires. Named Sheet Entry overlap choice selected five. |

### Y02 · Spatial annotation

[Public references and contract](retro-y02-annotation.md) · [REF-26 and evidence](../verification/retro-y02-annotation.md) · SCH-001 · 2026-12-23 · Linux X11 and native Wayland. Extended schemes DC-301, packing DC-302.

| ID | Design result | Interaction |
| --- | --- | --- |
| Y02a | TP50/51 belong to the new IDs. 17 after undo, 19 after redo. Fresh processes verified 17 renames and two additions then empty ECO. | Tools → Annotation → Annotate Schematics. Down Then Across, index 50, Reset All, Update, accept, Validate Changes, Execute Changes. |
| Y02b | R41/42 persisted. Direct reset changed all 19 and undid. Quietly applied the latest index to the two unset parts. | Tutorial Tab and Resume. Invalid zero, return from ECO and Esc, cancel Force. |
| Y02c | TP1 alone locked after reopening. Automated cross-sheet and conflicting-name regressions. | Ref lock, Update, validate and execute one change. Mixed-unit desktop remains unverified. |
| Y02d | Same readback on both backends. | Side-by-side at 1280×800 and stacked at about 900×620. Diagram, proposed rows, scope, counts and action buttons. |

### Y03 · Nested channels

[Contract](retro-y03-channels.md) · [Public sources, captures reviewed and results](../verification/retro-y03-channels.md) · SCH-005, SCH-013 · 2026-12-23 · X11 and native Wayland.

| ID | Design result | Interaction |
| --- | --- | --- |
| Y03a | Eight revised driver identities. Existing board components and tracks preserved. | Editor, Properties, undo/redo, save, physical tabs. Navigator Full Tree, BankB_Zone4 pin and net. |
| Y03b | Third bank adds four leaves. Child on a reused driver reopened with eight instances. | Design and canvas Sheet Actions, cancel and Enter or click. Place → Sheet Symbol, two corners. |
| Y03c | 16 findings on a renamed port, 12 after individual repair, zero after batch and save/reopen. | Filtered Design review, select old entry and port, directional action, sibling guidance, Ctrl+Z, Apply Port to All 4 Entries, Links. |
| Y03d | Removed active instance returned to logical sheet. | Ctrl+click, Ctrl+double-click, Up/Down Hierarchy, narrow mode, concurrent MCP undo. |

### Y04 · Scalar signal harnesses

[Contract](retro-y04-harness.md) · [Public references and evidence](../verification/retro-y04-harness.md) · SCH-009 · 2026-12-23 · X11 and native Wayland.

| ID | Design result | Interaction |
| --- | --- | --- |
| Y04a | Rejected blank entry then added one at the trunk. One connector and path after retraction and finish. | Place → Harness, context Signal Harness, Active Bar Wire menu, Tab, Space, Shift+Space, Enter, Backspace, Escape, Undo. |
| Y04b | Mismatched SPI and SPI_B compared, corrected and saved without retyping any declaration. | Hover, Design synchronization in both directions and Ctrl+Z, Properties project harness picker. Duplicate name blocked. |
| Y04c | Reordered child kept exact pin pairs. Wrong set diagnosed, corrected, undone and replayed. | MCP child placement, stale call, revision, undo/redo, ECO and reopen. Desktop Validate and Execute six changes, PCB Import Changes empty. |
| Y04d | Compact captions on the sheet and in sync. | Both Linux backends at normal and reduced size. Independent bodies and richer reuse remain DC-303–308. |

### Y05 · Local schematic snippets

[Contract](retro-y05-snippets.md) · [Public sources and results](../verification/retro-y05-snippets.md) · SCH-006 · 2026-12-23 · X11 and native Wayland.

| ID | Design result | Interaction |
| --- | --- | --- |
| Y05a | R1, D2, wire, label and four bindings captured. | Box select, Tools → Convert, New Schematic Snippet, Path → New Folder, cancel back twice and Create. |
| Y05b | Rename conflict retained both sources. Refused externally changed item. | Edit → Design Reuse, description search, legacy preview, Properties rename, ellipsis and F5. |
| Y05c | Two physically separate circuits with shared LED_A name. Only the first value and attached lead changed after editing. | Row context Place, Space, Escape, click, reissue and Enter, Properties, drag, undo/redo and reopen. |
| Y05d | Local cross-project reuse with library conflict guard. | MCP portable and ordinary controls. See review for backend and revision details. |

### Y06 · Sheet decoration and page settings

[Contract](retro-y06-drawing.md) · [Public sources and replay](../verification/retro-y06-drawing.md) · SCH-014/015 · 2026-12-23 · X11 and native Wayland.

| ID | Design result | Interaction |
| --- | --- | --- |
| Y06a | Bias and three shapes retained as independent decorations. | Place, Tab and resume, click, line Space, Backspace, Enter, Escape. |
| Y06b | Six shapes and two notes reopened, no editing handles in PDF. Child replacement protected. Drawing-only excludes ports, text-only selects both notes. | Edge, handle resize, box, drag, copy/paste, undo/redo and concurrent MCP edit, F2, tab cancel and delayed click. |
| Y06c | ANSI B landscape on one populated sheet. Source Drawn By excluded. | Design → Sheet Templates → Local, invalid file, cancel, review, apply and reopen. |
| Y06d | A4 and Tabloid PDF inspected. | Reference states and open questions recorded separately in review. |

### Y07 · Channel Demo

[Contract](retro-y07-exit.md) · [Archive and guide checks](../verification/retro-y07-exit.md) · 2026-12-23 · Linux X11 and native Wayland.

| ID | Design result | Interaction |
| --- | --- | --- |
| Y07a | Seven commits, 59 paths, all three added operations retained. | Local site, Atlas, wizard and progress pages exercised. |
| Y07b | Shared U2 and TP4, eight physical drivers, eight separate interface nets. | Packaged Projects → IO → BankB_Zone4 → Editor, Interfaces and zoom. |
| Y07c | All existing components and tracks retained. Reopened ERC and ECO clear. | Design → Update PCB Document, validate and execute 42, inspect, Save All and reopen. Shared edit and undo via MCP. |

### Z01 · Direct schematic print

[Contract and references](retro-z01-print.md) · [Independent reviews and tests](../verification/retro-z01-print.md) · 2026-12-23, Linux X11 and native Wayland. No real printer submission.

| ID | Design result | Interaction |
| --- | --- | --- |
| Z01a | Selected the closed child without switching the shared editor. Stale output blocked after live edit and undo. | File Print and Print Preview, Projects Print and Print Preview, Ctrl+P, reload, narrow scrolling, X and Escape. |
| Z01b | Four pages, four bookmarks and 15 links. Pages 2–3 renumbered and excluded links removed. | Current follows origin. Browsing excluded IO retained output subset. Pages From, checkboxes, clipping and recovery. |
| Z01c | Moved J3 labels clear of wires in PDF, title headings, zones, shared filenames, explicit number and mixed page sizes retained. | Use design size, A4 portrait, Gray, Actual Size, Fit, context zoom and toolbar Fit. |
| Z01d | Output snapshot retained through a range change. Existing PDF intact, fresh export verified. | Queue discovery, Refresh, no default, rejection, retry, Copies cancel, native Linux chooser cancel, overwrite and denied write. |

### Z02 · PCB composite print

[Contract and references](retro-z02-board.md) · [Review and measurements](../verification/retro-z02-board.md) · 2026-12-23, Linux X11 and native Wayland, simulated queues. DC-332–343 track adjacent gaps. Physical printers and Windows/macOS interaction unverified.

| ID | Design result | Interaction |
| --- | --- | --- |
| Z02a | Conflicting mirrored bottom-only job unchanged by direct print. | Both File and closed Projects Print and Print Preview commands, Ctrl+P, source, General, Pages, cancellation. |
| Z02b | Four-layer selection retained unfiltered layers. Applied color and order survived undo, redo, save, reopen and discarded edits. | Filter, partial group, clear, move up/down, swatch, Reset, Configure PCB Prints, Apply to Job. |
| Z02c | Measured five crossings in both orders, four reflected drill centers and controlled blind hole. Reimported Dual produced identical PDF. | Mirror, Show Holes, reorder, Gray, Mono, preview and simulated queue. Buried spans, slots and voids via engine tests. |
| Z02d | A4 1:1 measured 50.1 × 30.1 mm with stroke. Empty and oversized output blocked. | Narrow settings, Fit, 4× zoom, delayed discovery on Pages, rejection and retry. |
| Z02-DL (2026-12-27, [contract](retro-z02-board.md#default-copper-layer-amendment-z02-dl), [review record](../verification/pcb-default-copper-layers.md)) | Unprofiled composite copper layers now derive from the board's physical stack (bottom-to-top copper layers then `top_silkscreen` and `board_outline`) so a bottom-routed board's default PDF includes bottom copper. Customized job `layers` and explicit JSON profiles (including `{}`) stay verbatim; `profile: null` keeps type error. OutJob `PcbPrints` and `PCB.pdf` unchanged. Verified by macOS arm64 Rust engine, real CLI, stdio MCP and headless desktop `open_target` tests (see verification record for commands). | [Printed Data](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/printed-data) (Create Composite, Direct vs OutJob separation, public still Smart_PDF_Wizard15) and [CircuitMaker Print](https://www.altium.com/documentation/altium-circuitmaker/print) (render order), accessed 2026-12-27. Initial Pages layer set for File/Projects Print, Print Preview and Ctrl+P checked via desktop unit test of `open_target` on macOS. Interactive GUI windows on Linux X11/Wayland, native macOS interactive print session and physical printer handoff for the new default remain unverified. |

### Z03 · Drawing files

[Contract and references](retro-z03-files.md) · [Review and verification](../verification/retro-z03-files.md) · 2026-12-23. Linux X11 and native Wayland. See DC-344–349, including narrow toolbar navigation in Z05. No Windows or macOS runtime result.

| ID | Design result | Interaction |
| --- | --- | --- |
| Z03a | B only in duplicate group. Local ANSI B Landscape restored border, saved dimensions retained. | Inactive project context, cancel, retry, [Default], Save As, project Save, Panels → Properties → Page Options, template load recovery, close and reopen. Project menu tested on baseline. Earlier [File route](../verification/retro-01-drawing-default.md) not rerun end to end. |
| Z03b | First naming canceled without phantom files. Established A-only save preserved B disk bytes. | Native Save As confirmation, Ctrl+S, Save All, prior [R02](../verification/retro-02-save.md) targeting and copy controls. |
| Z03c | Case then stem change preserved IDs and unstaged Git state. Prior format recovered under new name. | History submenu and direct Rename, Enter, undo, redo, Local History → Restore to Editor and explicit save. |
| Z03d | Both embedded IDs retained on migration. B-only job unaffected by A and B direct output. Exclusion retained bytes, explicit deletion removed selected disposable file. | Coupled save review and cancel, direct print to fake queues, File PDF export, dependency refusal and recovery. |

### Z04 · Drawing views

2026-12-23 · DOC-005/009/010 · [Public references and expected paths](retro-z04-views.md) · [Review, fixtures and limitations](../verification/retro-z04-views.md) · private X11 and native Wayland/KWin unless noted. Partial. DC-350–357 remain open.

| ID | Design result | Interaction |
| --- | --- | --- |
| Z04a | ANSI B assembly plus two opposite foils from above and Front. Measured 100 × 60 mm for all planar outlines in 2:1 PDF. | Place, Additional Views, attached projection, click, Enter, double-click, preset, Silkscreen, foil and side. Outside click and Enter refused, Escape cleared. |
| Z04b | Four foil and drill control, opposite span probes, repeatable variant masks and linear scaling (MCP and PDF). Profile and drill reopened. | Upper right handle changed 2 to 1.8. Independent X11 Front/Top and cancel. Full layer removal and all numeric paths unverified on desktop. |
| Z04c | TP2 rotation and movement persisted only on release. Cancel saved byte-identical drawing. | Ctrl-drag plus Space, Escape with Ctrl still held. Multi-override, overlapping captions and full BOM variation not repeated. |
| Z04d | Circle crop, nominal section, dependent removal and undo. PDF title clearance independently checked on X11. | Pick, resize, drag marker, Space during cut drag, recover from outside marker, context properties on detail and cut. Rectangle and every intermediate cancellation unverified here. |
| Z04e | Two drawings changed independently from stale to current. Discarded PCB change blocked PDF. Save All preserved 53 mm and four-page publication. | Tools and page context Import Changes From named PCB, Ctrl+S versus File → Save All. Missing component repair and job membership retest incomplete. |

### Z05 · Drawing navigation and editing

2026-12-23 · DOC-008 · [Contract and public references](retro-z05-edit.md) · [Linux comparison](../verification/retro-z05-edit.md). X11 and native Wayland/KWin, private Power IO copies. Partial. DC-358–362.

| ID | Design result | Interaction |
| --- | --- | --- |
| Z05a | Same profile coordinates after zoom release, zero pixel drift in sampled interior. Saved BOM page order confirmed independently in PDF. | Middle zoom, Ctrl+right zoom, V,D and V,F, Previous/Next states at minimum, Page Options, filtered Bookmarks and reorder/undo. Properties overlays paper and can be closed. |
| Z05b | Assembly side applied to both views and undo restored the original pair. Other properties unchanged. | Shift-click reverse order, F11, directional selection, S popup, Ctrl+A sheet highlights and count. Full multi-edit remains open. |
| Z05c | Six alignment results verified by MCP. Parent and explicitly selected dimensions moved once. Line rotation/reflection survived reopen. | Nudge, Shift, G, Ctrl+Shift+G, Shift+E, drag with Ctrl+Shift, M,S and signed XY including invalid input, Space/X and cancel. |
| Z05d | Three new IDs, two remapped links. Restored cut via Undo. Unrelated destination rejected lone child. | Ctrl+C/X/V between tabs, Edit → Paste at Cursor, Escape, page context inspection, Save All and reopen. |

### Z06 · Associative dimensions

DOC-004/004a · 2026-12-23 · [Sources and tasks](retro-z06-dimensions.md) · [Evidence and limitations](../verification/retro-z06-dimensions.md). Disposable Power IO, Linux X11 and native Wayland unless specified.

| ID | Design result | Interaction |
| --- | --- | --- |
| Z06a | Offset parallel edges separated by 36 mm gave 36.000 for Linear and Aligned in both reopened PDFs. | Main Place menu, live length to projected span on hover, both edge picks and text position, repeat, Enter, right-click and Esc. |
| Z06b–c | New J1 anchor gave 18.000 to top, unchanged on invalid release. Repaired a displaced edge and undid. | Select, drag handle, cancel and drag text. Tools refresh, missing feature, F11 and graphical repick. Minimum width selected handles and reference panel checked. |
| Z06d–e | Signed ordinates and converted inch limits checked independently. 25.4 mm example in bilateral, symmetric and limits output. | X11 reviewer and MCP/PDF checks. Repeated datum groups, scale and style gaps DC-363–366. Full style dialog permutation unverified. |

### Z07 · Annotations and graphics

2026-12-23 · [Public references and tasks](retro-z07-graphics.md) · [Review](../verification/retro-z07-graphics.md). Separate X11 and native Wayland copies unless marked.

| Task | Design result | Interaction |
| --- | --- | --- |
| DOC-011 Z07a | Two leaders to J1/J2 agreed with item 7 in the reopened PDF and parts table. | Main Place, Annotations, Callout, two targets, second right-click exit, branch vs tag context, Shift+Delete, Space preview, cancel, restore, undo and redo. |
| DOC-011a Z07b | Round target eligibility checked after reference changes. | Orange J2.2 rim, click, Esc, drag to J1.1 and F11 on both desktops. Wider frame editing remains DC-368. |
| DOC-013 Z07c | Region went from four vertices to five and back in saved geometry. Three-point arc present in independent PDF. | Direct Place, Backspace, close, select and Ctrl-drag. Midpoint moves side. |
| DOC-008 Z07d | Found BOM on first and Atlas on second sheet in separate drawings. | Ctrl+F, Enter, F3, result and selection at minimum size. Advanced search DC-370. |
| DOC-014 Z07e | Overhanging TEXT rejected before mutation, inch line became 25.4 mm and three other items remained editable. | File → Import from DXF on page two, typed path, error, retry, Ctrl+S, fresh reopen. |

### Z08 · Tables and publication

DOC-002/003/006/012 · 2026-12-23 · [Sources and expected results](retro-z08-publication.md) · [Review and limits](../verification/retro-z08-publication.md). X11 and native Wayland on disposable Power IO unless specified.

| ID | Design result | Interaction |
| --- | --- | --- |
| Z08a | J1 and J2 printed as item 7 quantity 2. Skip J1 split marked DNP from fitted J2 in separate MCP check. | Main Place → Bill Of Materials below assembly, click, Escape, Projects Save and tab Close. |
| Z08b | 16 distinct items across ANSI B and A4. Missing row blocked export even outside the selected range. | F11 height 27 mm, Reflow, select continuation, save, reopen, change Skip from 6 to 5 and retry after failure. |
| Z08c | Shared format retained different sheet names and contents. Existing file protected. | Typed path, Save Sheet Template, Load, apply to all. Tools → Save as Template, cancel and retry. |
| Z08d | Drawing 2 preview PDF and separately named job file identical, three A4 pages. One-page range exported ANSI B while viewing excluded A4. | Configure, choose preview separately from inclusion, Apply to Job, Ctrl+S, F9. Ctrl+P, Pages From, Export PDF and recovery. |
| Z08e | Reopened four-page drawing PDF identical. Stale set and export failed. | MCP get, set, save, PDF, refused overwrite. Command-level check. |

DC-373–376 retain table editing, generated schedules, controlled templates and extended PDF workflows. No physical printer used.

### Z09 · Power IO retrospective

2026-12-23 · [Release walkthrough](retro-z09-exit.md) · [Local package results](../verification/retro-z09-exit.md). See Z01–08 above for public references and limits.

| Task | Design result | Interaction |
| --- | --- | --- |
| DOC-002/004/007 | Both desktop runs produced identical three-page PDFs with a moved 50.000 mm measurement. | X11 and Wayland, File → New, Board documentation, inspect sheets, dimension, Escape then drag number, Save All, reopen in Projects and File → Export to PDF. Updated erroneous step 3. |
| DOC-005 | J1 moved in both reopened outputs, anchored board width stayed fixed. | Packaged MCP edit, visible stale warning, refused export, Tools → Import Changes From, Save All and fresh read. |

## 0.11.0 · Routed board revisions

| Task | Engineering result | Interaction and limits |
| --- | --- | --- |
| M01 A · MFG-001/002 | Direct and job Gerber reject rounding-only paste bridges. Positive control retained 1 µm. | Both Linux backends, Gerber Setup failure and retry. Job generator automated. [Sources and checks](../verification/011-m01.md) |
| M01 B · PRJ-001 | Ordered free-document backups survived concurrent workers and retry. | Ctrl+O, wire drag, Ctrl+S, undo, redo, File → Save As, cancel and new file on X11 and Wayland. [Checks](../verification/011-m01.md) |
| M02 §§1–4 · LAY-004/022 | Metric grid, safe far-side slide, rejoin and interior stub checks. Saved VIN12 routes verified against CAM. | X11 and Wayland Ctrl+W and slide. T cleanup, opposing directions and alternative controls tested separately. [Scope](011-m02.md) · [Evidence](../verification/011-m02.md) |
| M02 §5 · LAY-017 | Room choices and locks checked against exact pad spans and undo. | Both Linux backends, Route and Room Actions, pointer and Enter, boundary and lock prompts, Escape. Ambiguous paths can require manual work. [Checks](../verification/011-m02.md) |
| M03 §§1–3 · RUL-004/005 | Live antenna check refreshed on repair, undo and redo. CM5IO showed pending then zero antennae. | X11 and native Wayland, Tools → Design Rule Check → Manufacturing, Online master and Net Antennae, OK, Messages and Shift+V. [Scope](011-m03.md) · [Checks](../verification/011-m03.md) |
| M03 §§4–7 · RUL-004/005 | Batch distinguishes marginal overlap from an open gap. Verified waiver isolation, save/reopen and unchanged plots. DC-382 covers separate patches on one island. | Both Linux backends, Rules and Constraint Manager, report navigation, Messages double-click and repair by rerouting. Check replacement width (DC-381). [Checks and limits](../verification/011-m03.md) |
| U1 · PRJ-001/003/005, COL-001 | Undo across a disk save, restore exact sheet and board bytes, keep unrelated local changes, intermediate history, ownership stamps and retry. [Contract](011-undo.md) | Tracked Power IO, drag F1, Ctrl+S, Ctrl+Z, save, Ctrl+Y and repeat on X11 and Wayland. Compared editor and Git indicators separately. [Evidence and DC-383](../verification/011-undo.md) |
| N1 · PRJ-001/002/005, COL-001, IO-001 | [Native names](011-names.md). New defaults, retained legacy paths, hierarchical KiCad save/reopen, identical manufacturing files and repeatable local release. | New Project, Project → Add New to Project, Ctrl+S, inspect generated suffixes and reopen the board on X11 and native Wayland. [Checks and limitations](../verification/011-names.md) |
| IO-001 · [Repeated placements](kicad-project-import.md#repeated-placement-corrections--io-001--2026-12-23) | Dual translated and mirrored rule areas, fabrication mismatches rejected, assembly annotations reported and open-shell placements retained offline. [Retest](../verification/external-boards.md#repeated-placement-retest) | Linux project import-kicad to new destinations, review notices, save, reopen, ERC, ECO and DRC. No UI changes. Import Wizard gestures and alternate platforms were not repeated. |
| W11 · ENV-001/002 · [PA3–4](retro-03-panels.md) and [V5b–c](visual-v5.md) | Preview resulting panel topology after removal, project document insertion, exclude covered editor targets and preserve layout on Escape. | [Power IO caption and tab drags](../verification/visual.md#landing-feedback), X11 and native Wayland, 2026-12-23. Alternate native panel windows use the compositor on Wayland. |
| W11 · ENV-001 · [PA3 frame ownership](retro-03-panels.md#frame-ownership--pa3--2026-12-23) | Tab groups stay together through a split, activation, collapse and layout restore. Verified all four directions in tests. | [Power IO on X11 and native Wayland](../verification/visual.md#frame-ownership), 2026-12-23. Drag by name and tab, check peer and directional cues, switch tabs and reopen. |
| W11 · ENV-001 · [PA2–4 tab ownership](retro-03-panels.md#tab-ownership-by-display-mode) | One frame strip or edge rail. A standalone float has no strip and rejects grouping. Preserves detached groups and legacy singleton layouts. | [Power IO, 2026-12-23](../verification/visual.md#tab-ownership-by-display-mode). X11 and Wayland pin, hover, click, dismiss, float, cancel, redock, group and detach together. |

## M1 migration baseline

2026-12-24 · IO-001–006 · [Audit, source map and replay](../verification/013-migration-audit.md) · [Reviews](../verification/013-m01.md) · [Plan](../plans/0.13.0.md)

| Check | Evidence and gaps |
| --- | --- |
| Design | Linux CLI Dual reopened after source retirement, one exact multi-contact group, empty ERC, DRC and ECO. Missing child and equal-count contact swap rejected before publication. Inspection lacked a mismatch diagnostic (DC-412). |
| Interaction | [KiCad chapter](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import) and REF-57 mapped to preexisting [Q01](../verification/retro-q01-wizard.md) and open choices DC-413/414. Audit only. No new desktop verification or new format claim. |

## M2 migration wizard

2026-12-24 · IO-001/002 · [Contract](013-m02.md) · [Checks and independent review](../verification/013-m02.md) · [Plan](../plans/0.13.0.md)

| Check | Evidence and gaps |
| --- | --- |
| Design W2–5 | Dual on Linux X11 and native Wayland. Full conversion and empty-board choice survived source removal, save and reopen. ERC/DRC empty, ECO zero vs three. Dirty Power IO remained available. Only full conversion carries the routing. |
| Interaction W1–6 | [KiCad wizard](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import) and REF-57. Startup and active File → Import Wizard, typed path, Remove, missing source recovery, analysis, proposed project, Back, review, Next to publish and Finish. Group ownership follows G1. No new keystroke or context entry identified. Library selection, mapping, log options and batches have separate milestones. |

## M3 standalone migration

2026-12-24 · IO-001/002 · DC-114 · [Contract](013-m03.md) · [Review and reproducible controls](../verification/013-m03.md) · [Plan](../plans/0.13.0.md)

| Check | Evidence and gaps |
| --- | --- |
| Design D2–4 | Independent root sheet and PCB, offline edits, paired library requirement disclosed. Repeated sheet, unbound symbol, disconnected, singleton and repeated pads and independent copper. Missing counterpart prevents ECO. No project rules inferred. Directly attached labels can block rotation (DC-416). |
| Interaction D1–4 | Linux X11 and native Wayland. [KiCad wizard](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import), REF-57, File → Import Wizard from startup and dirty workspace, typed path, review, Finish, switch via tab and try Design synchronization. Ctrl+Z, Ctrl+Y, Ctrl+S and offline reopen. Alternate picker and other OS coverage limited. Legacy reader DC-116 open. |

## M4 library migration

2026-12-24 · IO-005 · DC-115 · [Contract](013-m04.md) · [Review and controls](../verification/013-m04.md) · [Plan](../plans/0.13.0.md)

| Check | Evidence and gaps |
| --- | --- |
| Design L2–3 | Independent library pair, inherited part and combined Dual project. Source retirement, explicit binding, ECO transfer and A/K physical pad verification on both Linux desktops. Native pair consolidates selected files. No installed library registration. |
| Interaction L1–3 | [KiCad library list](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import) and REF-57, X11 and native Wayland. File → Import Wizard, empty or populated design page, library paths, analysis, destination, review, Finish. SCH Library → Place to free sheet. P,P → Details → preview and Place to paired sheet, Update PCB Document, Validate, Execute and Save All. |

## M5 layer mapping

2026-12-24 · IO-001/002 · DC-118 · [Contract](013-m05.md) · [Review](../verification/013-m05.md) · [Plan](../plans/0.13.0.md)

| Check | Evidence and gaps |
| --- | --- |
| Design K1–3 | Independently parsed asymmetric four-layer films and drill set. Offline paired and loose swaps, width edit, undo/redo, matching ECO and preserved findings. Locks for partial drills and scoped rules. DC-417 retains independent mechanical layer editing. |
| Interaction K1–3 | [Guide p.12](https://files.resources.altium.com/sites/default/files/2022-11/Migration%20Guide%20KiCad%20Layout%20to%20Altium%20Designer-2.pdf#page=12), REF-57. X11 and native Wayland. File → Import Wizard, layer grid with pointer and keyboard, Escape, reset, Back, acknowledgement and completion. Destination editor and lock feedback are independent choices. No published alternate entry established. |

## M6 schematic migration

2026-12-24 · IO-001/002 · DC-413/416 · [Contract](013-m06.md) · [Review](../verification/013-m06.md) · [Plan](../plans/0.13.0.md)

| Check | Evidence and gaps |
| --- | --- |
| Design S2–5 | KiCad 10.0.6 XML versus native pin membership, repeated RETURN scope, shared VCC, changed ERC, saved colors, empty ECO, connected rotation and physical assignments after offline reopen. DC-418 retains coincident text. DC-175 separate OrCAD/xDX graphics remain outside this import. |
| Interaction S1–5 | [Guide p.11](https://files.resources.altium.com/sites/default/files/2022-11/Migration%20Guide%20KiCad%20Layout%20to%20Altium%20Designer-2.pdf#page=11) and [editing preferences](https://www.altium.com/documentation/altium-designer/preferences/schematic). X11 and native Wayland. File → Import Wizard, toggle, Back, completion, Project → Validate PCB Project, drag body with Space, Edit → Move → Drag, Escape, Undo/Redo and reopen. Native passive option defaults off to preserve electrical roles. |

### M7 board migration

2026-12-24 · IO-001/002 · DC-299/384/414/415 · [Contract](013-m07.md) · [Review](../verification/013-m07.md) · [Plan](../plans/0.13.0.md)

| Check | Observation |
| --- | --- |
| Design | Three-net and differential controls compared with KiCad CLI 10.0.6. Placement-specific Fab captions followed rotation in Draftsman PDF. Native reopen, MCP stage/side reports and independently parsed legends confirm only the assigned reference changed. Rule-specific unsupported precision requires manual review. |
| Interaction | [KiCad import](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import) and REF-57 p.11. File → Import Wizard, General → PCB Import Options → mapping → review → completion, Tools → Testpoint Manager. Linux X11 and native Wayland. Explicit stage and portable fonts. No alternate menu, Windows or macOS verification. |

### M8 mechanical migration

2026-12-24 · IO-004/001/002 · DC-385 · [Contract](013-m08.md) · [Review](../verification/013-m08.md) · [Plan](../plans/0.13.0.md)

| Check | Observation |
| --- | --- |
| Design | Reopened CM5 IO and synthetic sheet. Verified transformed bounds and occurrence count, incomplete coverage warnings, solid STEP omissions and eight disclosed sub-grid copper joins against independent readers. Multiple distinct assets per footprint rejected (DC-419). Surface preview does not certify mechanical fit. |
| Interaction | [3D Bodies](https://www.altium.com/documentation/altium-designer/pcb/3d-bodies), [STEP](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/mechanical-data-import-export) and REF-09/57. File → Import Wizard, 3, Top, material pick vs hole, Shift+Z, primary offset and Save All. Linux X11 and native Wayland including constrained editor. Floating editor substitutes for Properties. Desktop file chooser for solid exchange, alignment tools, Windows and macOS unverified here. |

### M8A multiple mechanical dependencies

2026-12-24 · IO-001/002/004/005 · DC-419 · [Contract](013-m08a.md) · [Review](../verification/013-m08a.md) · [Plan](../plans/0.13.0.md)

| Check | Observation |
| --- | --- |
| Design | Mixed assemblies with repeated and hidden models, isolated same-name assets, unavailable reference, distinct transforms and opacity. CLI and MCP after source retirement, Open Cascade solid counts before and after repair. Component-level solid status alone is insufficient for partial coverage. Translucent depth sorting remains approximate. |
| Interaction | [3D Body](https://www.altium.com/documentation/altium-designer/pcb/3d-bodies). X11 and native Wayland. Import Wizard, PCB 3, pick, occurrence selector, edit Z, switch and cancel, reapply, Show, repair missing STEP, history, Save All and reopen. Local floating editor and shared footprint scope. See review for limits. |

## M8B mechanical drawings

2026-12-24 · IO-001/002/005 · DC-417 · [Contract](013-m08b.md) · [Review](../verification/013-m08b.md) · [Plan](../plans/0.13.0.md)

| Check | Observation |
| --- | --- |
| Design | Repeated front and pre-flipped bottom footprints, paired user layers, drawings and fields. Checked named independent 1:1 print geometry against KiCad SVG and Gerbonara film equality. Malformed duplicate hide and fill blocked. Native text and chord approximation. |
| Interaction | [Mechanical layers](https://www.altium.com/documentation/altium-designer/pcb/mechanical-layers). X11 and native Wayland wizard mapping, idle L, eyes, collapse, keyboard, conflicts and Escape, unlocked and locked deletion, undo, line placement and coordinate edit. Shift+R then L while moving twice, save, retire, print. See review for untested alternatives. |

## M8C shared label anchors

2026-12-24 · IO-001 · DC-330/418 · [Contract](013-m08c.md) · [Review](../verification/013-m08c.md) · [Plan](../plans/0.13.0.md)

| Check | Observation |
| --- | --- |
| Design | Lamp VCC and LOCAL_ALIAS share K. Poppler bounds independently separated pin, aliases, reference and value. Connected rotations, mirror, no-connect, history and reopen. Automatic layout is local and bounded. Deliberate manual placement may overlap. |
| Interaction | [Altium capture tutorial](https://www.altium.com/documentation/altium-designer/tutorial/capturing-schematic). X11 and native Wayland. Wizard, zoom, select displaced name, center and rotate, Auto, connected drag, P N, Tab, 12V then GND by click and Enter, Esc, Ctrl+S, Ctrl+P. Light gray versus red cross, Space X cancellation and Y drop and undo. See review for unverified paths. |

## M8D import loss audit

2026-12-24 · IO-001/002/004/005 · [Contract](013-m08d.md) · [Review](../verification/013-m08d.md) · [Findings](../verification/013-m08d-audit.md) · [Plan](../plans/0.13.0.md)

| Check | Observation |
| --- | --- |
| Design | Six KiCad demo projects, both loose documents, CM5 IO and independent synthetic controls. Compare source net membership, film and drill witnesses and reopened state. Five stock project refusals and an unsafe width-rule pass. See DC-420–433, DC-116, DC-203 and DC-412 for correction and retest. |
| Interaction | [KiCad migration](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import). Reader audit uses prior wizard gestures and records entry filters, recovery and untested paths. No new desktop behavior or parity credit. Replay after corrections and in M12. |

## M8E imported rule precision

2026-12-24 · IO-001/002 · DC-420 · [Contract](013-m08e.md) · [Review](../verification/013-m08e.md) · [Plan](../plans/0.13.0.md)

| Check | Observation |
| --- | --- |
| Design | Width bounds and adjacent nm, scopes and ties, class and pair checks, clearance, drills and independent Gerber and NC sizes. Native board minima can be stricter than observed source checks. Inspect diagnostics for exact values when coarse native units coincide. |
| Interaction | [Routing rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/routing). X11 and native Wayland wizard, Design → Rules and Physical, Tools → Design Rule Check, Messages, Edit Rule, layer override, history and restart. Ctrl+W and 3, route at maximum and read back. See review for limits. |

## M8F oriented and eccentric lands

2026-12-24 · IO-001/002/005 · DC-421 · [Contract](013-m08f.md) · [Review](../verification/013-m08f.md) · [Plan](../plans/0.13.0.md)

| Check | Observation |
| --- | --- |
| Design | ecc83-pp_v2 all three paths, nine matching groups and nine G85 slots. Copper and mask compared with KiCad, including combined rotated and displaced synthetic pads. Four high-precision contact cases independently confirmed. Detached CAM slot electrical verification unavailable. U101.1 passed separately. Full complex_hierarchy still blocked in M8G/J/M. |
| Interaction | [Pad controls](https://www.altium.com/documentation/altium-designer/pcb/pads-vias). X11 and native Wayland wizard, PCB → Design → Pad Stacks, choose occurrence, Save as Copy, modify offset, invalid input, recovery, Save to Project, Components placement, Update PCB, Validate, Execute, undo/redo, Save All and offline reopen. Planar preview and protected definition copy. Direct Altium child mutation differs. Other gestures and platform limits in review. |

## M8G nested and renamed designs

2026-12-24 · IO-001/002 · DC-422 · [Contract](013-m08g.md) · [Review](../verification/013-m08g.md) · [Plan](../plans/0.13.0.md)

| Check | Observation |
| --- | --- |
| Design | Paired nested control with three documents, seven instances, four components and three exact groups. Shared port synchronization, undo, redo, offline reopen, no ECO. D2-specific copper and silk retained, competing annotation choices reviewed. Source ONE/TWO dangling labels also reported by KiCad. Q301 and bus aliases remain release blockers. |
| Interaction | [Channel reference](https://www.altium.com/documentation/altium-designer/schematic/creating-multi-channel-design). X11 and native Wayland import, explicit choice in Log of Analyzing, wrong-choice recovery, Back, review, publish, physical tabs, Ctrl+double-click ascent and descent, Navigator, Editor, Properties, Design → Synchronize Sheet Entries and Ports and Save All. Alternative Tools navigation and non-Linux platforms unverified in this replay. |

## M8H exact scalar names

2026-12-24 · IO-001/002

[Contract and sources](013-m08h.md) · [Evidence](../verification/013-m08h.md) · [ADR 0160](../adr/0160-exact-signal-names.md)

| Check | Observation |
| --- | --- |
| Design | KiCad 10 XML compared by pin group, including two unrelated /A/B networks. Data alone renamed to Sensor. Offline CLI comparison empty and MCP preserved DATA on D3.A/D4.A. Poppler confirmed separate captions and partial negation. Stock PIC remains blocked on J1 units and Q1 artwork. |
| Interaction | [Net labels](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity). X11 and native Wayland wizard, sheet label selection, case-sensitive Net Name, Enter, Escape, undo/redo, PCB update, validation, execution and Save All. Place → Net Label, Tab, resume and repeat on wire. Exact matching is specific to new KiCad migrations. Windows and macOS untested. |

## M8I grouped buses and classes

2026-12-24 · IO-001/002 and SCH-004 · [Contract](013-m08i.md) · [Results](../verification/013-m08i.md) · [Ownership](../adr/0161-bus-members-and-classes.md)

| Check | Observation |
| --- | --- |
| Design | Paired USB mapped two physical pairs across HOST and DEV. Added unused SHIELD, confirmed generated HOST retained only two nets after offline reopen and comparison was empty. Removing generation removed HOST alone. Conflicting source ranges require repair. Whole and subset native classes exercised in engine tests. Stock Minima remains blocked on drawing, off-board parts and tenting. |
| Interaction | [Altium buses and harnesses](https://www.altium.com/documentation/altium-designer/schematic/buses-signal-harnesses), [Class Generation](https://www.altium.com/documentation/altium-designer/accessing-defining-managing-project-options#class_generation). X11 and native Wayland Wizard, select group label, Properties → Bus Alias, correct duplicate, apply, undo, redo, Project Options, cancel/reopen, named harness generation, ECO validate/execute, Design → Classes, Save All, reopen, drag child, undo. Net Classes uses the current rules editor. Native section creation on the desktop and non-Linux backends unverified in this replay. |

## M8J symbol display modes

2026-12-24 · IO-001/002/005 · [Contract](013-m08j.md) · [Results](../verification/013-m08j.md) · [Display identity](../adr/0162-symbol-display-modes.md)

| Check | Observation |
| --- | --- |
| Design | Paired alternate resistor is twice Normal height. Changed drawing while preserving links. Saved Alternate 1 as a library preference with the placement still Normal. No ECO after source retirement. New R3 used Alternate 1. Six schematic stroke controls and both loose stock schematics matched XML pin groups. Caption placement remains open in M8J3. |
| Interaction | [Altium symbol display modes](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol) and [Part Properties](https://www.altium.com/documentation/altium-designer/schematic/placed-components). X11 and native Wayland File → Import Wizard, zoom, select, Properties → Graphical → Mode, Ctrl+Z/Y, SCH Library, filter, Tools → Mode, View → Toolbars → Mode, save default, Save All, reopen, Alt+Right/Left, Place, click and Escape. Local explicit default button. Windows and macOS unverified. |

## M8J2 component participation

2026-12-24 · IO-001/002 · [Contract](013-m08j2.md) · [Evidence](../verification/013-m08j2.md) · [Data model](../adr/0163-component-participation.md)

| Check | Observation |
| --- | --- |
| Design | Projected four schematic LINK pins to two pads. Sixteen board/BOM/fitting/simulation combinations compared with KiCad exports and native outputs. Refit and reset variant changed purchasing and placement, optional paste openings fell from four to two with copper and mask unchanged. Retired sources and reopened. All 221 isolated Minima schematic groups match. Stock Minima still requires drawing and board work. |
| Interaction | [Altium component Type](https://www.altium.com/documentation/altium-designer/schematic/placed-components) and [Variants](https://www.altium.com/documentation/altium-designer/design-variants). X11 and native Wayland Import Wizard, Back, Finish, select and double-click, General → Type, recover missing mapping, Tab, Resume, placement, Escape, delete, undo, redo, Project → Variants or C,V, refit, switch in Projects, reset, ECO validation and execution, Save All. Schematic Only is a local electrical role. Missing common search and tab structure DC-440. Context-menu variant route, mixed selection and non-Linux desktops unverified here. |

## M8J3 component lettering

2026-12-25 · IO-001/002/005 · [Contract](013-m08j3.md) · [Evidence](../verification/013-m08j3.md) · [Storage](../adr/0164-symbol-lettering.md)

| Check | Observation |
| --- | --- |
| Design | Three pin offsets, twelve rotation/mirror instances and two loose stock imports compared to KiCad CLI. XML membership matched all six files. PDF Q301, PIC Q1, diode and resistor lettering, visible footprint and Lot fields checked. Ubuntu Light substitutes for KiCad lettering. Logical sheet plots do not demonstrate printing every physical instance. Active functions M8J4, custom power artwork M8K. |
| Interaction | [Altium parameters](https://www.altium.com/documentation/altium-designer/schematic/parameters) and [pin controls](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol). X11 and Wayland Wizard, direct selection, drag, undo and redo, double-click owner, Parameters → Lot · Other, edit text, visibility, Autoposition, Save All, offline readback. Q201/Q301 switched on physical tabs. Edit Library Parts uses local millimeter dimensions and angle buttons. Non-Linux, mixed DPI and context-menu editing unverified here. |

## M8J4 pin functions

2026-12-25 · IO-001/002/005 · [Contract](013-m08j4.md) · [Evidence](../verification/013-m08j4.md) · [Storage](../adr/0165-pin-functions.md)

| Check | Observation |
| --- | --- |
| Design result | Partial, complete, early, omitted IDs, default, unknown, reversed, opposite output and mixed role controls. Independent XML, ERC, PDF and native saved-state checks. CLK to BUSY changes ERC while temporary and checked names leave the assignment alone. Hidden supply connections distinguish explicit contacts from a passing wire. Field 14 protects old readers from silent override loss. Shared NC singletons counted once per physical terminal. |
| Interaction | [Component Pins](https://www.altium.com/documentation/altium-designer/schematic/placed-components) and [library](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol), REF-66. X11 and native Wayland, File → Import Wizard, name click, multiple checks, temporary name, locked grid, dropdown and confirmation, Enter and Escape, F11, eyes, search, mixed selection, definition conflict recovery and Save All. Lock and hidden controls above grid, local electrical confirmation. No claim of live comparison. Sorting, mixed DPI, channel and swap gestures with alternates unverified. |

## M8K sheet drawings

[Contract](013-m08k.md) · [Checks](../verification/013-m08k.md) · IO-001/002/005 · 2026-12-25

| Check | Evidence |
| --- | --- |
| Design result | Unaltered Minima schematic, seven native polygons, 221 matching KiCad XML groups and identical logo mask at 600 dpi. Control paths, rounded corners, stroke suppression, historical dashes, fills, offline edits and embedded data checked separately. Annotation, image and PCB fidelity require their own checks. |
| Interaction | [Drawing objects](https://www.altium.com/documentation/altium-designer/schematic/drawing-objects), REF-67. X11 and native Wayland. File → Import Wizard, Use KiCad colors off and back on, Place → Drawing Tools, shared corner and cubic handle edits, segment Insert and vertex Delete, Properties fill, undo, redo and save. Indexed grid in Properties with Apply. DC-316 tracks line ends and DC-321 tracks remaining drawing tools. |

## M8K2 schematic directives

[Contract](013-m08k2.md) · [Evidence](../verification/013-m08k2.md) · [ADR 0167](../adr/0167-schematic-class-ownership.md) · IO-001/002/005 · 2026-12-25

| Check | Evidence |
| --- | --- |
| Design result | Reopen after source removal. Checked 131 XML, class and exclusion controls, including the same anonymous group by terminal identity and controls with SPICE output. Recomputed Default clearance under class withdrawal and reviewed synchronization. Native Blanket containment differs explicitly from KiCad region overlap. Very tight visible field bounds still depend on approximate text metrics. |
| Interaction | [Directives](https://www.altium.com/documentation/altium-designer/schematic/directives) and [Classes](https://www.altium.com/documentation/altium-designer/sch-pcb/classes), REF-68. X11 and native Wayland Wizard, Parameter Set, Add Class, Blanket, overlay, Backspace, Escape, occurrence and scope checks, edits, Project Options and Update PCB → validate → execute → refresh → save and reopen. Denser field rows, text buttons and shared Properties. No claim for all source variables, all input timings or additional rule editors. |

## M8K3 power port artwork

[Contract](013-m08k3.md) · [Evidence](../verification/013-m08k3.md) · [ADR 0168](../adr/0168-power-contacts.md) · IO-001/002/005 · 2026-12-25

| Check | Evidence |
| --- | --- |
| Design result | After removing sources, compared net groups for physical and virtual supplies, local scope, transformed contacts, drive assertions and physical component participation. Checked all 101 installed supply styles and the PIC ground in PDF. Name, visibility, style and field position survive reopening. Font substitution affects spacing. Drive reporting defaults differ. |
| Interaction | [Power Ports](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity), REF-69. X11 and native Wayland regulator, Wizard switches and Back, PIC and custom selection, preview, eye, text location, style change and restoration, connected move with rotation and reflection, undo and save. KiCad Custom is an extension. Selection count, expanded net sections and advanced typography differ. |

## M8K4 sheet text and tables

[Contract](013-m08k4.md) · [Evidence](../verification/013-m08k4.md) · [ADR 0169](../adr/0169-sheet-text-and-tables.md) · IO-001/002/005 · 2026-12-25

| Check | Evidence |
| --- | --- |
| Design result | Compare individual frame and cell contents, XML groups, visual plots and saved project after source retirement. Validated alternate sizes, signed rotations, merged spans, cross-cell update, undo, repeat-channel variables, eight previously missing Minima strings and unchanged ECO. Bundled font metrics change line breaks. See DC-447 for a separate physical PDF option. |
| Interaction | [Text Objects](https://www.altium.com/documentation/altium-designer/schematic/text-objects), REF-70. X11 and native Wayland Wizard, cell owner, delayed click, F2, double-click, F11, inline confirmation and discard, drag, resize and transform. Place → Text Frame with Tab, newline, preview and Enter, and Place → Text String. Tables are a local extension. Notes, broader type controls and expression authoring remain DC-318–320. |

## M8K5 schematic images

2026-12-25 · IO-001/002/005 · [Contract](013-m08k5.md) · [Checks](../verification/013-m08k5.md) · [ADR 0170](../adr/0170-schematic-images.md)

| Check | Evidence |
| --- | --- |
| Design result | Compare KiCad CLI XML, picture positions and overlapping pixel samples after source retirement. 26 standalone controls, offline linked sheets with edited R2, two embedded images and verified print dimensions. Paper and edge blending differ. Copperfold embeds files and uses explicit replacement. |
| Interaction | [Graphic (Image)](https://www.altium.com/documentation/altium-designer/schematic/drawing-objects), REF-71. X11 and native Wayland Wizard, Place → Drawing Tools → Graphic (Image), Tab configuration, both corners, Enter, Cancel, repeat and Esc. Double-click, F11, replacement after bad file, frame handles, aspect, transform, lock, duplicate, delete, undo/redo and reopen. Linux fallback chooser tested. Native portal and other platforms unverified. DC-321 covers further primitives. |

## M8L via and pad protection

2026-12-25 · IO-001/002/005 · [Contract](013-m08l.md) · [Checks](../verification/013-m08l.md) · [ADR 0171](../adr/0171-via-process-intent.md)

| Check | Evidence |
| --- | --- |
| Design result | Reopen without sources, compare both faces, copper and drills to KiCad CLI, including mirrored blind and buried spans, inherited and explicit states, versioned zero margins and TP101. 338 file comparisons. Check provenance through edit history. Schedule and manifest include span and process details, inaccessible faces cannot request a coating. J1 units and H104 zone connections still block complete paired examples. |
| Interaction | [Pads and vias](https://www.altium.com/documentation/altium-designer/pcb/pads-vias), REF-72. X11 and native Wayland, File → Import Wizard, Back, Next, Finish, overlap chooser, pinned Properties, Shift-selection, Top-only reset, Tab, Undo/Redo and save. Mask Expansion invalid value, Cancel, Esc and Apply. F9 with visible schedule in Output Job. Copperfold uses a schedule for imported process settings. Full mask rules DC-129 and process type authoring DC-448. Other entries and untested interactions in review. |

## M8M board strings

2026-12-25 · IO-001/002/005 · DC-427 T2/T3 · [Contract](013-m08m.md) · [Checks](../verification/013-m08m.md) · [Decision](../adr/0172-board-captions.md)

| Check | Evidence |
| --- | --- |
| Design result | Compare paired and standalone imports after source retirement against KiCad 10.0.6. Alpha and literal agree, title changes replot, hidden fields remain absent. Gerbonara confirms opposite film assignment, RV2 and RV5 position with measurable font differences. All 80 mixer pin groups match. Copper lettering remains M8M2. |
| Interaction | [Text objects](https://www.altium.com/documentation/altium-designer/pcb/text-objects), REF-73. X11 and native Wayland File → Import Wizard, double-click String, F11 owner, hidden Comment, visibility, edit, move, parameters, undo/redo, Ctrl+S, restart, failed F9 on unknown variable, Restore source and successful Output Job. No live Altium comparison. X2 and per-film Mirror unverified. |

## M8M2 copper lettering

2026-12-25 · IO-001/002 · DC-427 · [Contract](013-m08m2.md) · [Checks](../verification/013-m08m2.md) · [Decision](../adr/0173-copper-text.md)

| Check | Evidence |
| --- | --- |
| Design result | Unmodified complex_hierarchy, paired and standalone controls, top, bottom and inner plots, gaps, contact, cutouts, exterior CM5 IO note, reopen after source removal. Substituted strokes require review. Physical measurements and limits in the linked checks. Internal mesh verified, 3D display scaling DC-165. Full edge rule matrix DC-285. |
| Interaction | [PCB text](https://www.altium.com/documentation/altium-designer/pcb/text-objects), REF-73/74. X11 and native Wayland File → Import Wizard, PCB1, F11, Locate, review, move, L, repeat, Space, Shift+Space, keypad +, Esc, Shift-click across faces, drag, undo and reopen. Per-string migration review is a Copperfold decision. |

## M8N footprint identity

2026-12-25 · IO-001/002/005 · DC-428 · [Contract](013-m08n.md) · [Checks](../verification/013-m08n.md) · [Decision](../adr/0174-embedded-footprint-identity.md)

| Check | Evidence |
| --- | --- |
| Design result | Stock mixer, standalone, paired and local library controls. Contact-specific diagnoses, retained names and unit membership, source-offline comparison, zero mixer ECO rows and eight pads on three bottom films. Full PIC still requires DC-435, DC-449, DC-451 and DC-452. |
| Interaction | [Placed components](https://www.altium.com/documentation/altium-designer/schematic/placed-components), REF-75. Private X11 and native Wayland File → Import Wizard, Back, Finish, Tools → Footprint Manager, select, filter, keyboard navigation, Validate, Properties and Show PCB. Inspection uses the project copy. Broader model management and comparison remain DC-450, DC-154 and DC-155. |

## M8N2 internal connections

2026-12-25 · IO-001/002/005 · DC-287 · [Contract](013-m08n2.md) · [Checks](../verification/013-m08n2.md) · [Decision](../adr/0175-internal-connections.md)

| Check | Evidence |
| --- | --- |
| Design result | Pin and pad groups, repeated numbers, physical-only contacts, assignment, mixed inheritance, conflicting nets, partial ECO and back annotation. Verified offline after edits. Internal bridges change open checks without adding Gerber strokes. PIC remains blocked separately. |
| Interaction | [Jumper tutorial](https://www.altium.com/documentation/altium-designer/components-libraries/working-with-jumper-components), REF-76. X11 and native Wayland Place → Component, Properties, Tab during movement, pad Net, curved line, View and N visibility, designation lookup, Design transfer both ways, save and reopen. Started schematic examples via MCP. See checks for tested paths and limits. |

## M8N3 custom lands

2026-12-25 · IO-001/002/005 · DC-451 · [Contract](013-m08n3.md) · [Evidence](../verification/013-m08n3.md) · [Decision](../adr/0176-custom-land.md)

| Check | Evidence |
| --- | --- |
| Design result | Calibrated six-film comparisons across 124 conversions, plus 20 linked opening tests. JP1 land separation and shared window measured against original PIC output. Saved edited copy, placed R3 by ECO, routed to an ordinary pad and read both endpoints. M8N4 owns P101 and H101, M8N5 placement angles, M8R effective zone overrides. |
| Interaction | [Custom pad stack](https://www.altium.com/documentation/altium-designer/pcb/custom-pad-stack), REF-77. X11 and native Wayland Wizard, Design → Pad Stacks, protected copy, vertex editing, independent opening, correction, Escape, Undo/Redo, F12 by face, L, Ctrl+W and Save All. Local library edit substitutes for direct placed-child changes. DC-230 covers outline conversion and stack authoring. See checks for unverified routes. |

## M8N4 mechanical hardware

2026-12-25 · IO-001/002/005 · DC-452/454/455 · [Contract](013-m08n4.md) · [Evidence](../verification/013-m08n4.md) · [Decision](../adr/0177-linked-hardware.md)

| Check | Evidence |
| --- | --- |
| Design result | Six linked holes × 16 settings in three modes, position and BOM comparisons offline. Four plated stacks and eleven mixed hardware controls, independent Gerber and drill comparisons after relocation and flip. 174/175 unchanged isolated owners. J701 footprint dimension pending DC-429 in M8O. Stock PIC naming and Minima geometry and STEP remain release blockers. |
| Interaction | [Altium pad stack](https://www.altium.com/documentation/altium-designer/pcb/pads-vias), REF-64/78. X11 and native Wayland Import Wizard, Type, BOM switch, bore selection, placement, undo, redo, Save All, ECO, offline reopen and Design → Pad Stacks. Linked pinless items extend manual Mechanical and Graphical types to preserve source synchronization. |

## M8N5 placed component angles

2026-12-25 · IO-001/002/005 · [Contract](013-m08n5.md) · [Evidence](../verification/013-m08n5.md)

| Check | Evidence |
| --- | --- |
| Design result | Signed noncardinal placements on either side. Compared 636 films, 180 placements, 32 plated slots and six STEP models. Offline edits and group transforms retained contact and ECO results. Restricted IPC profiles still refuse unsupported geometry (DC-459). |
| Interaction | [Altium placement tutorial](https://www.altium.com/documentation/altium-designer/tutorial/component-placement-routing-board), REF-79. X11 and native Wayland paired import, Properties, hold and rotate, flip, reset at eccentric pad, pause and cancel, group pivot, lock refusal, undo, redo, save and reopen. Same-side mirroring and panel details remain DC-458/460. |

## M8O board annotations and geometry

2026-12-25 · IO-001/002/004/005 · [Contract](013-m08o.md) · [Evidence](../verification/013-m08o.md) · [Decision](../adr/0179-board-profiles.md)

| Check | Evidence |
| --- | --- |
| Design result | Analytic contour and cutout tests, non-exact joins, mechanical PDFs, ownership, copper review, DRC and repour. 175 isolated footprints including J701 and eleven paired hardware film comparisons. Full CM5 IO 210 pin groups, 24 dimensions and one alignment mark. Unmodified Minima still blocked by DC-430 and PIC by DC-456. Independent lettering differs. |
| Interaction | [Altium design details](https://www.altium.com/documentation/altium-designer/pcb/including-design-details), REF-80. X11 and native Wayland wizard, layer selection, dimension hover, witness and extension editing, numeric entry, repeated placement, cancellation and offline reopen. Library preview checked in source only. DC-218 retains wider native families, DC-077 general construction, DC-461 narrow layout and colors. |

## M8P supplied 3D models

2026-12-25 · IO-001/002/004/005 · [Contract](013-m08p.md) · [Evidence](../verification/013-m08p.md) · [Decision](../adr/0180-import-models.md)

| Check | Evidence |
| --- | --- |
| Design result | Both ecc83 projects reopen with 3,156 triangles per valve. Directed boundary match on all source faces. All six local Minima files retained in isolated controls. Seven-solid connector independently checked in both orientations. Four approximate Hailo surface patches, no solid exchange for sheets or VRML. Seven negative-width logos preserved within 1 µm. Intact Minima remains blocked at DC-462 and DC-465. See also DC-464 for fine plot quantization and M8Q for default stack differences. |
| Interaction | [Altium body properties](https://www.altium.com/documentation/altium-designer/pcb/3d-bodies), REF-81. Private X11 and native Wayland File → Import Wizard, cancel analysis and retry, Finish, retire sources, PCB → 3 → Components → 3D Body, Show, opacity, offset, cancel, Apply, measure, undo/redo, Save All and reopen. Scroll for Apply. Local embedded placement editor. Linked source options, full snap table, lock, Layer, color override and free placement outside this check. See DC-463 for revision latency. |

## M8Q fabrication and placement

2026-12-25 · IO-001/002/004/005 · [Public sources and checks](013-m08q.md) · [Independent evidence](../verification/013-m08q.md)

- Result. Paired and loose placement controls, physical-only solder nuts, independent eligibility and area exclusion, stack declarations, common plot registration, asymmetric rear placement, X2 aperture classes and fine overlays checked after source retirement. CM5 IO group and STEP checks passed. Stock Minima J701 and sub-grid patterns, PIC naming and large-job IPC remain release checks under M9, M8U and M10.
- Interaction. X11 and native Wayland Import Wizard Back and Finish, Design → Layer Stack Manager, Pad Stacks, Save All, Undo/Redo, OutJob setup, invalid origin recovery, cancellation, filters and F9. REF-82 differences and unverified variants, alternate entries and editing paths in the evidence. Public-reference comparison only.

## M8R zones and teardrops

2026-12-25 · IO-001/002/004/005 · [Contract and sources](013-m08r.md) · [Independent checks](../verification/013-m08r.md)

- Result. Tested source priority, pad and footprint inheritance, hatch, islands, clipping, threshold, conflict and contact after native reopen. Verified 165 attached teardrops and host edits, undo, six-layer mounting and jumper controls and J4 continuity. Cache difference notices require review. Stock paired Minima and PIC remain M9 controls.
- Interaction. X11 and native Wayland File → Import Wizard, PCB, Tools → Polygon Pours → Polygon Manager, context repour, membership, priority, shelf and restore, Tools → Teardrops, Add, Remove, Cancel and history. REF-83 differences and unverified alternates in the review. Advanced taper authoring remains DC-225.

## M8S legacy migration

2026-12-25 · IO-001/002/004/005 · [Contract and public sources](013-m08s.md) · [Independent checks](../verification/013-m08s.md)

- Result. Legacy projects, loose sheets and supplied caches, offline library placement, net classes and edited plot checks. ECC83 matched all 13 connectivity groups and 33 holes after retirement. Legacy pours have measurable differences. Review refill and silk before fabrication.
- Interaction. X11 and native Wayland File → Import Wizard from startup and editor, typed paths, Next, Back, explicit library repair, source-change refusal, Finish, schematic title, board inspection, DRC and Save All. Narrow checks included wrong file, Remove, cancellation and dirty editor. Native picker and other systems unverified.

## M8T offline references

2026-12-25 · IO-001/002/004/005 · [Contract and sources](013-m08t.md) · [Independent checks](../verification/013-m08t.md) · [ADR 0182](../adr/0182-offline-component-references.md)

- Result. Paired and loose references, embedded files, source retirement, saved identity, wrong checksums and missing dependencies. Public KiCad amplifier and IBIS examples retained every referenced model file and matched 13 and nine groups respectively. Retained files with unsupported settings remain unbound. DC-467/468 track link authoring and IBIS simulation.
- Interaction. X11 and native Wayland File → Import Wizard, missing PDF retry via Back, Parameters → Links and part context References. Verified exact clipboard and offline file exports, cancellation, collision refusal and permission errors. Additional scrolling at narrow width. Other platforms and full manual model replacement gestures unverified.

## M8U tuning patterns

2026-12-25 · IO-001/002/004/005 and LAY-006 · [Contract and public sources](013-m08u.md) · [Independent checks](../verification/013-m08u.md) · [ADR 0183](../adr/0183-tuning-patterns.md)

- Result. Offline native reopen and actual edits of four CM5 IO and fifteen Minima PCB patterns, including sub-grid identity, lane ownership, removal, explosion and history. Direct USB measurements and saved paired Trombone output. Original Minima whole-project conversion still needs the separate J701 comparison and corrected ground refill in M9.
- Interaction. Linux X11 and native Wayland Wizard and Route menus, Tab, Escape, pattern choices, pickup, gauge, resizing, Shift slide, Ctrl movement, refusal, save, reopen, Delete and Undo. Partial coverage of Active Bar, alternative context paths, filtering, pivoting, arbitrary bends and shared edits. No claim of complete shortcut or visual equivalence.

## M9 migration evidence

2026-12-26 · IO-001/002 · [Contract and public sources](013-m09.md) · [Independent checks](../verification/013-m09.md) · [ADR 0184](../adr/0184-import-evidence.md)

- Result. Verify equal-count pin changes and duplicate zone refusal before publication. Reopen offline and compare exact groups, bindings, geometry and physical films. PIC, CM5 IO and Minima imported. Preserve the J701 mismatch as a live finding even after losing the report. Regenerated pours differ locally, and native DRC findings remain. No CAM or manufacturing equivalence claim.
- Interaction. X11 and native Wayland startup wizard, General Options, pointer and keyboard toggles, Back, Escape, warning-only Finish, Messages restore, filter, sort, source detail, linked object navigation, live repeated channel, clear, restore and export. Public documentation and derived scenarios. Native Windows and macOS gestures and live Altium comparison unverified.

## M10 batch migration

2026-12-26 · IO-001/002 · [Contract and public sources](013-m10.md) · [Independent checks](../verification/013-m10.md) · [ADR 0185](../adr/0185-migration-ownership.md)

- Result. Two same-name projects, explicit shared child, stale dependency and destination collisions. Publish reviewed subsets via CLI and job-scoped stdio. Retire inputs and compare reopened documents, placements, net assignments and reports. Check linked P101 placement exclusion against BOM. Long CM5 IO DRC and generation complete with progress and inspection, ten clearance findings retained. Exercise changed and reused model bytes.
- Interaction. Linux X11 and native Wayland File → Import Wizard, entered and browsed designs, selection, standalone, Back and rescan, destination repair, Finish and recovery through Open Project → Recent, Messages → Import. Both exercised Tools → Design Rule Check and File → Generate Outputs. Multiple results open individually. See verification for keyboard, narrow window, cancellation and platform limits. No claim of simultaneous Altium project-group loading.

## M11 format feasibility

2026-12-26 · IO-003/006, A4a–g · [Contract](013-m11.md) · [Assessment and evidence](../verification/013-format-feasibility.md) · [Reviews](../verification/013-m11.md)

- Result. Native variant population, ECO, reload and manufacturing checks plus an independent KiCad XML, board and drill comparison establish checks for a future translator. Neither vendor import nor reverse KiCad export is implemented. Custom OrCAD and xDX power graphics remain DC-175.
- Interaction. Public wizard, CIS fields, importer selection, reporting, parameter and connectivity options, link recovery and finishing sequence mapped to proposed paths. No corresponding Copperfold desktop command to exercise. Both platforms unverified for these transfers. No shipping capability added.

## M12 migration qualification

2026-12-26 · IO-001/002 · DC-441/466 · [Contract](013-m12.md) · [Evidence and limits](../verification/013-m12.md) · [Conditional lands](../adr/0186-conditional-lands.md)

- Result. Independent plots on both legend faces, preserved lock and group ownership, recovery stress and real lock contention, four-layer conditional via and pad cases, drills, repeated STEP bodies with source removed and rule default controls. The [evidence](../verification/013-m12.md) distinguishes cached flashes from regenerated copper and records differences. Check contacts and clearances before manufacturing.
- Interaction. Public references in M2, M8P, M10 and M12, checked 2026-12-26. X11 and native Wayland. File → Import Wizard at startup and over an edited project, invalid path, Back, narrow review, Finish, Messages and switching. Graphic selection, drag, Escape, Enter, lock, Delete, undo and redo. Tools → Polygon Pours → Repour All, layer tab and Shift+S. Components in 3D, change one body, apply, undo and redo, Save All and offline inspection. Ctrl+S on the PCB alone leaves the footprint library dirty. Alternate entry points beyond the linked replays remain unverified.
- Full output. Minima was also tested with its original registration and bottom overlay enabled. The shared-vertex contour correction preserved holes and islands. See the independent area and edge checks in the [qualification record](../verification/013-m12.md). Whole-board silkscreen equivalence remains unverified.

### 2026-12-26 · W11 W14 · Desktop baseline

[0.14.0 plan](../plans/0.14.0.md) · [M1 audit contract](014-m01.md) · [Observation record](../verification/014-m01.md)

- Design check. On independent hierarchical Power IO copies verify root and child sheet identity and no editor revision on opening Preferences. Linux X11 and native Wayland displayed the expected hierarchy and revision zero before the dialog. This is a visual baseline. Persistence and engineering results require the later task exercises.
- Interaction check. Launch by project path, click the upper-right gear, inspect System – General and footer against [Preferences](https://www.altium.com/documentation/altium-designer/preferences), checked 2026-12-26. Both backends reached the page. Category reset and file transfer remain open for M2. No shortcut or alternate entry credit.

### 2026-12-26 · W11 · Preference scopes and portable profiles

[M2 contract](014-m02.md) · [Independent checks](../verification/014-m02.md) · [Preferences](https://www.altium.com/documentation/altium-designer/preferences) and [selective recovery](https://www.altium.com/documentation/knowledge-base/altium-designer/reset-the-altium-designer-configuration-to-the-installation-defaults), accessed 2026-12-26.

| Check | Linux X11 and native Wayland design result | Interaction and recovery |
| --- | --- | --- |
| DC-001 T1/T3 | Reset View alone, System branch then all. Only all dropped the separate Backup change. Applied reset survived restart. Both copied projects unchanged. | Gear, selected tree row and parent, defaults menu, dirty marks, Apply and Escape exercised. T then P opened Schematic General at narrow width. Full keyboard tree navigation, PCB recall and detached routes unverified in this run. |
| DC-002 T2/T3 | Exported draft without applying. Restored View only, preserving General. Startup changed only shared document restoration. Concurrent profile and changed file were rejected. | Typed paths through Save and Load. Empty selection disabled OK. Review stayed fixed after the Wayland correction. Local .cfprefs replaces DXPPrf. Browse, physical workstation transfer, Windows and macOS unverified. |

### W11 · Editor shortcuts · 2026-12-26

[Public references and checks K1–5](014-m03.md) · [Desktop replay and review](../verification/014-m03.md) · ENV-004 DC-003. Linux KWin X11 and native Wayland on separate hierarchical Power IO copies.

| Check | Design result | Interaction and recovery |
| --- | --- | --- |
| K1–3 | Shift+F taken by Wire, F7 retained independently. PCB Ctrl+W still started routing. | Ctrl+click Place → Wire and Active Bar, listings, menu and View routes, conflict owner, reserved and same-frame input, Cancel and OK. Detached B retested. |
| K4–5 | Wire placed and undone after restart. Reclaiming Shift+F preserved F7. Project unchanged. | Stage help, Esc, Undo, Restore command, table reset, stale write, profile transfer by test. Native picker, cross-machine migration and Windows/macOS unverified. DC-476/477 track broader coverage. |

### W11 · Menu and toolbar commands · 2026-12-26

[Checks B1–7 and references](014-m04.md) · [Independent review and pilot](../verification/014-m04.md) · ENV-003/004, DC-380. Linux KWin X11 and Wayland, disposable routed Power IO.

| Check | Design outcome | Entry and recovery |
| --- | --- | --- |
| B1–2 | J1–F1 changed to an airwire, undo restored the track, redo removed it and final undo, save and reopen preserved the fixture. | Pointer, Alt+U and U,U, all five access letters, Down/Enter and Escape. Cancellation kept the project unchanged. Scope access verified separately from lock and room boundary permutations. |
| B3–6 | Copied Wire assigned F7 independently. The original retained Ctrl+W. Profile-level changes kept engineering files intact. | Double-click unused area, right-click link and duplicate, modifier drags, empty main recovery, restart. Locked to known actions. Fixed sections, supported images and missing specialist popups documented separately. |
| B7 | Active Bar reused Net Label. Help changed wire mode and removed the pending anchor. No extra edit. | Hold and right-click on group, Shift+F1 choices before and after a point, planning mode then shape handles. Local F1 guidance. Windows and macOS unverified. |

### W11/W14 · Graphical editing and navigation · 2026-12-26

[Controls and sources G1–6](014-m05.md) · [Review, measurements and limits](../verification/014-m05.md) · ENV-003 · DC-027/030/315. Power IO copies, nested KWin X11 and native Wayland.

| Check | Design outcome | Entry and recovery |
| --- | --- | --- |
| G1–3 | Independent guarded Wire and Track, other kinds still available. Selection alone left fixtures unchanged. | Gear or T,P, search, Primitives, All Off, wheel, individual ticks, OK. Plain skipped, Shift picked, blank retained and re-click cleared. Both lists and narrow page inspected. |
| G4–5 | TP4 lead finished at pin, undo, save and reopen restored original. No component movement after cancellation. | P,W, edge, Tab pause, resume, Shift+F1 and Esc. P,T edge motion, measured speed and unit changes. Selected R1 to edge, cancel before release, Z → Zoom Last and D2 selection. Logical center indicator substitutes for pointer warp. |
| G6 | Burst enclosure and paced enclosure selected the same four items. Zoom during enclosure retained its starting corner. | Two Page Ups, drag across R1/D2. Ctrl+A and replacement text passed ordered input test. A late Wayland modifier can still insert a literal character. Physical comparison, Windows and macOS remain unverified. |

### 2026-12-26 · W11/W14 · M6 project ownership

[Contract and public sources](014-m06.md) · [Linux review](../verification/014-m06.md) · [Native drop adapter](../adr/0190-linux-drop-delivery.md). Isolated KWin X11 and native Wayland on disposable Power IO copies.

| Check | Design outcome | Entry and recovery |
| --- | --- | --- |
| W1 | Only second manifest and dependencies created, named sheet gained wire on reopen. Original fixture identical. | File → New → Project, second row Add New to Project → Schematic, immediate tab activation, File → Save As, cancel, child Save As, reopen, P,W and Ctrl+S. |
| W2 | No output on cancellation. Returned to correct editor or wizard. | Ctrl+O, Save Project Group As and KiCad library Add repeated with editor or field focus change, private GTK portal and fallback. DC-255 retains cross-platform checks. |
| W3 | Valid free peers in order with last active and named missing file. Failed batch retained previous draft and invalidated generation. | GTK URI source over editor and Footprints Batch Generator list. Miss, same names in separate folders, repeat, missing path and corrected retry. Separate hosts and unusual transports excluded. |
| W4 | Board and schematic retained, project unchanged. | Split Vertical, Ctrl+Tab and reverse, tile, merge, horizontal split, panel preview and F4. Focus main window to close. No new physical display-loss, mixed DPI or separate-host results. |
| W5 | Distinct successor served DRC and persisted new sheet, fresh opener saw it. | Nested and virtual KWin, successor started during 200 ms lock, client presented buffers. Earlier timeout not reproduced. |

### 0.14.0 M7 · Project navigation · 2026-12-26

[Contract and public sources](014-m07.md) · [KWin X11 and native Wayland](../verification/014-m07.md) · [Storage](../adr/0191-location-marks.md). Disposable Power IO fixtures.

| Check | Design outcome | Entry and recovery |
| --- | --- | --- |
| N1 | Drawing and two library types showed the inactive page or item without edits. | System → Design Insight, hover inactive tab icon, traverse to preview and click library item. |
| N2 | IO child and +5V map appeared with logical and physical details. | Hover after hyperlink, Esc and Ctrl+Alt. Alt+double-click probe with ordinary hover disabled. |
| N3 | No invocation on preview, one expected HTTP(S) destination on request. Invalid scheme explained. | Hover Datasheet, bare URL and invalid target. With preview off, right-click Datasheet → Hyperlink → Open URL to local browser substitute. |
| N4 | IO2 read-only, correct history targets and power links. | Navigator tab, hierarchy click and double-click, expand component, Show Graph, Back, Forward, Show Signals, Shift+C. System → Navigation, Alt+click C1 before and after including power. |
| N5 | Board slot overwrite preserved other slot through restart. Schematic same-number slot independent. Fabrication bytes unchanged. | J, Set Location Marks, Location Marks, Ctrl+Z, Ctrl+Y, Ctrl+S, reopen, recall. |
| N6 | Mask io* returned four physical targets. String J3 at (48, 10) mm. U2_IO2 protected from Delete. | J, Net or String, ?, Enter, type mask and dismiss. Origins coincident in fixture. Empty Error Marker list. Ctrl+Shift+wheel synthetic X11 caveat in DC-025. |
| N7 | Current and open gave 15, project 17, footprint library 25 pads and symbol library 35 pins. | Shift+F on C1, Apply Open, Cancel Project, repeat and follow U2 through Messages. Repeat from pad and symbol pin using whole library scopes. |

### 0.14.0 M8 · Selection · 2026-12-26

[Contract and public sources](014-m08.md) · [Independent review and replay](../verification/014-m08.md). Disposable routed Power IO and imported Dual, KWin X11 and native Wayland.

| Check | Design outcome | Entry and recovery |
| --- | --- | --- |
| A1 | Distinct F1 pad, VIN12 track and component. | Double-click overlap, move pointer down from pad to track, isolated preview follows row. |
| A2–3 | Concave sheet outline contained D1, C1, two labels and one wire. Mixed PCB outline around F1 gave three objects. | S → Lasso Select, drag and release. PCB Space during drag, release then click corners, Enter. |
| A4–5 | Two stored capacitors restored and moved together with wiring. Lock refused replacement, no fixture edits after Undo. | Ctrl+4, blank, Alt+4, drag and Ctrl+Z. Ctrl+Q, Lock and Escape, attempted Ctrl+3. Eight slots visible at 900 × 600. |
| A6–7 | Five stored objects available after clearing mask. Imported PCB retained 14 in session, no persistence after restart. | Ctrl+Shift+3, Shift+C, Alt+3. Dual Ctrl+A, Ctrl+6, Alt+6, Ctrl+S, reopen and repeat. |
| A8 | Properties narrowed five to two components and restored five. | F11, Types → Component then Clear. Partial selections checked separately. |
| A1/A7 | Concentric fills 6 → 4 → 6 mm, pads 2 → 3 → 2 mm. Idle Ctrl rectangle stored both pads, no fills. | Two clicks then Shift+Tab in canvas. Ctrl-drag from blank, Ctrl+4, Ctrl+Q. |
| A1/A8 | Incomplete wire refused storage. Deletion retained the elbow and TP5 branch. Undo restored IO_OUT. | Repeated click, Shift-click C1, F11 → Types → Wire, Ctrl+3, Delete then Ctrl+Z. |
| A1/A4 | One track stored after cycling from F1 pad. Plain Tab expanded instead. | Shift+Tab then Ctrl+7 and Ctrl+Q compared with unmodified Tab in separate runs. |

### 0.14.0 M9 · Find and reuse · 2026-12-26

[Contract and public sources](014-m09.md) · [Review, limitations and retests](../verification/014-m09.md) · [Expression subset](../filter-expressions.md). Disposable routed Power IO, hierarchical IO, stacked copper and imported Dual. KWin X11 and native Wayland.

| Check | Design outcome | Entry and recovery |
| --- | --- | --- |
| Q1–2 | C1 through C3 only. With D1 retained, three matches and four selected. Project 17 versus open sheet 15. | Shift+F, C1, Designator C*, Same, Create Expression, repeated Apply and Cancel. Project Documents marked closed hits review only. |
| Q3 | Six exact CLI and MCP sets at unchanged revision. No mismatch comparing 6,803 field values against their typed equality and inequality expressions. | See review for probe inputs. Desktop selection state requires an interactive snapshot. |
| Q4 | IsWire retained 28 through invalid syntax. Valid empty set gave zero. Mask protected F1 under GND tracks, Dim allowed pad pick. Library 3 of 35 pins or 2 of 25 pads selected locally. | F12, Enter, Shift+C in canvas, List Matches for C*. Whole Library and repeat. Other definitions listed without switching. |
| Q5 | Ground pads or vias 19 versus 43 without grouping. | PCB Builder, Add Condition, Or, missing net error, Shift range and Ctrl+Right, GND, OK, Apply to All. |
| Q6 | Original search options and C* expression loaded after restart. | Add To Favorites, cancel and inspect empty manager, repeat with OK. Y loads favorite. Earlier strings available with generated names. |
| Q2/Q4 snapshot | 17 unselected parts stayed in List Matches and Properties. Explicit reevaluation returned zero after selecting all 17. | Shift+F, C1, Selected false Same, Create Expression, OK. Compared both inspection buttons with Apply. |

### 2026-12-26 · W11 W14 · M10 List and Properties

[Editing multiple objects](https://www.altium.com/documentation/altium-designer/editing-multiple-design-objects) checked 2026-12-26. [L1–6](014-m10.md) · [Evidence](../verification/014-m10.md) · ENV-006/007.

- Design result. Disposable routed Power IO. Pasted distinct values to C1 and C3, left C2 unchanged, inspected saved identities and unmodified PCB. Separate designator formula produced exactly two ECO proposals. Two GND width edits reopened at 275400 nm, no other geometry differences. Imported KiCad Dual exercised dependent teardrop retirement and restoration with Undo.
- Interaction. KWin X11 and native Wayland. Shift+F12, Edit, text filter, cell and range selection, Ctrl exclusion, F2, Escape, header drag and restart, F11 and mixed Properties, Smart Edit, Ctrl+Shift+V, reversed column sort and identity rejection, Reset All, headerless pairing, narrow preview, Cancel, Undo, Redo and Save. DC-492–497 track adjacent spreadsheet work.

### 2026-12-26 · W02 W07 W08 W11 W14 · M11 Cross-selection

[Altium cross-selection](https://www.altium.com/documentation/altium-designer/sch-pcb/cross-probing-selecting) and [placement](https://www.altium.com/documentation/altium-designer/pcb/placing-components/advanced-tools), checked 2026-12-26. [X1–8](014-m11.md) · [Evidence](../verification/014-m11.md) · ENV-005.

- Design result. Power IO. Exactly two +5V pins selected their own pads and conversely. IO_IN selected three pads and two tracks. Pending +5V width survived a GND probe. Ordered placement, partial cancellation, Undo, Redo, reopen and pick-place export matched C1 and R1 positions and first rotation. Fresh KiCad Dual import matched an open compiled counterpart.
- Interaction. KWin X11 and native Wayland. Split Vertical, Tools and keyboard toggles, Properties, Shift selection, marquee, Part Actions, I,C and T,O,C, rotation, Esc, tab switch, Constraint Manager → Physical, Properties menu, context probe and Shift+C. Probe settings use a menu instead of a dedicated Properties pane. DC-498/499 track broader probing and project folders.

### 2026-12-26 · W02 W04 · M12 Clipboard and repeated edits

[Schematic techniques](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques) and [shortcut table](https://www.altium.com/documentation/altium-designer/shortcut-keys/schematic-editors), checked 2026-12-26. [P1–8](014-m12.md) · [Evidence](../verification/014-m12.md) · SCH-011.

- Design result. Power IO duplicates, external text frames, native labels as ports, bus expansion into eight port/wire/label rows, sorted and incremented arrays reopened. Same PCB. Conflicting signal contact refused. Clipboard template rendered in Inkscape. DC-318 and DC-500–503 retain Notes, flat connector, external grid and image, library and harness work.
- Interaction. KWin X11 and native Wayland. Edit → Copy As Text and Smart Paste, Ctrl+C/V/R, Ctrl+Shift+V, source and option grids, Enter, click, Space, Escape, Undo, Redo, Save and Graphical Editing. Canvas gives Smart Paste priority over a conflicting distribution key. Use Edit → Align for vertical spacing. See evidence for alternate paths and untested combinations.

### 2026-12-26 · W02 W04 · M13 Editing feedback

[Public references and R1–7](014-m13.md) checked 2026-12-26 · [Acceptance and limits](../verification/014-m13.md). Derived cases on Power IO, USB and library copies, KWin X11 and native Wayland.

| Workflow | Design result | Interaction |
| --- | --- | --- |
| SCH-019 R1 | Replacement persisted at original anchor with PCB unchanged. | Delayed second click and F2 select full text, Escape cancels, Enter commits. |
| LAY-003 R2 | Component X edit persisted, Undo and Redo, DRC clean. | Mixed selection, type filter and clear, Parameters search, Location Apply and Cancel. |
| LAY-028 R3 | Both extension edits moved the correct end and Undo restored it. | Preview and Tab retain visible grips at 930 × 620. |
| LAY-006 R4 | Paired Ctrl edit changed length, Undo restored original vertices. | Compact gauge, Tab, body and edge hints, Shift+G and Escape. |
| R5–6 Libraries | Invalid pitch rejected, corrected preview, J4 saved and reopened. | References, manager preview, BGA wizard, repeat and cancel. DC-450 and DC-467 remain. |
| DOC-008 R7 | J2.2 to J2.1 reattachment survived history and reopen. Removed drill blocks output. | Place → Annotations → Center Mark, orange hover, click, Escape, drag intersection, F11, change width, pattern and rotation, undo and reopen. |

### 2026-12-26 · ENV-008 · M13A Installation and update

[Altium Installation](https://www.altium.com/documentation/altium-designer/installation-management/installing) and [Updates](https://www.altium.com/documentation/altium-designer/installation-management/extending), reviewed 2026-12-26. [U1–7](014-m13a.md) · [Derived scenario and evidence](../verification/014-m13a.md) · [ADR 0192](../adr/0192-update-activation.md).

- Design result. KWin X11 and native Wayland. Complete disposable signed packages, registered stable entry, retained older executable, dirty Power IO revision saved and reopened. Matching design bytes after restart. CLI and MCP selected the active version. Rollback, refusal of invalid signature, failed launch recovery and protection of user files checked. Hosted release and native Windows and Mac paths unverified.
- Interaction. Direct startup offer and Help → Check for Updates… replace the account-based Updates tab. Cancel, Escape, unavailable metadata, Retry, Update now, progress, Restart now, save review, Keep previous, recovery and removal exercised on Linux. See review for tested variations and remaining platform limits. No dedicated update key or context command established.

### 2026-12-26 · 0.14.0 M14 · [Contract and references](014-m14.md) · [Independent review](../verification/014-m14.md) · [Inventory comparison](../verification/0.14.0-audit.md)

- Design result · On prior Power IO copies, U1 X changed from 17 to 18 mm with cancel, apply, undo, redo and restart. Independent document reads agreed. CM5 IO 210 groups matched, no ECO, origin guard blocked output. See DC-506 for the unresolved hatch case.
- Interaction · KWin X11 and native Wayland. Missing project notice, recent recovery, Projects, cross selection in both directions, Properties, save, reopen and Tools → Design Rule Check passed with the limits recorded in A3. No native Windows or macOS or live Altium comparison. Other paths retain their milestone-specific status.

### 2026-12-26 · 0.14.0 M15 · [Qualification contract](014-m15.md) · [Source inventory](../verification/014-m15-discovery.md) · [Evidence](../verification/014-m15.md)

- Design · Installed Linux archive and disposable 0.13 Power IO. Bulk C1/C3 rename, C2 unchanged, two proposed PCB changes without execution, joint undo/redo and independent saved-state reads. Fresh packaged design unchanged after checks. Solver recovery, package integrity and offline guide controls in Q4.
- Interaction · KWin X11 and native Wayland. Preferences → View, F12 filter, List Matches, widen SCH List, Edit, Ctrl selection, F2 cancellation and invalid batch, Smart Edit preview, Design → Update PCB Document, Close, undo and save. Tutorial substitutions and replay details in Q1–2. No native Windows/macOS or public update delivery claim.

### 2026-12-27 · 0.15.0 M1 · PRJ-001–007 and MEC-001–005

[Public requirements](015-m01.md) · [Audit](../verification/015-project-mechanical-audit.md) · [Review and acceptance](../verification/015-m01.md). No workflow status promotion.

- Design · Packaged Power IO copies unchanged after Save All and after offline return of a missing PCB. Relative helper exposed DC-377 with a retained native backup. No physical clearance inferred from display.
- Interaction · KWin X11 and native Wayland. Gear → Data Management, File → Save All after scrolling, missing row context, close and recent reopen, 3, L, Ctrl+D, Shift+Z and 2. REF-102 controls compared including compact dock. Native pickers and exact measurement remain separate. DC-508 local ZIP packaging and DC-509 collaborative change reconciliation stay open.

### 2026-12-27 · 0.15 M2 · PRJ-001/003/005

[Benchmark contract](015-m02.md) · [Workloads and evidence](../verification/015-m02.md). Native changed-save and selected-document checks use synthetic additions. Power IO and CM5 IO compare real CLI no-edit writes, reopened MCP data and unchanged file bytes. This measurement adds no desktop interactions. M1 covers existing controls. No crash, electrical, hosted or visual parity inference.

### 2026-12-27 · 0.15 M3 · PRJ-001/003/005

[Contract](015-m03.md) · [Review](../verification/015-m03.md)

- Design · Typed and opaque data survived warm series, PCB-only publication protected siblings. Changed predecessor after selection rejected, including resume. Dirty external changes before selection and full interruption handling continue in M6.
- Interaction · Linux KWin X11 and native Wayland, disposable Power IO. Drag C1 down, Ctrl+S, Ctrl+Z, open PCB and File → Save All. Quit and reopen, all design bytes match. No new control or alternate entry observation. The file change does not imply cross-platform parity.

### 2026-12-27 · 0.15 M4 · LAY-003/007 and ENV-003/006

[Scope](015-m04.md) · [Public references, results and limitations](../verification/015-m04.md)

- Design · Original and clipped track shapes and hits compared on generated copper. Undo restored unchanged Power IO design on disk. Carrier navigation left native conversion untouched.
- Interaction · KWin X11 and Wayland. Power IO overlay click, Esc, double-click candidate previews, yellow selection, track slide and Ctrl+Z, Ctrl+S, reopen. CM5 IO PgUp, right pan, PgDn. Full controls unchanged. No new tutorial or cross-platform claim.

### 2026-12-27 · 0.15 M5 · ENV-003 and PRJ-001/003/005

[Contract](015-m05.md) · [Long session measurements and review](../verification/015-m05.md)

- Design · Check historical bindings, changed and inactive libraries, retained payloads, redo branches, rejected stale actions and restored bytes. The saved project reopens with fresh session history.
- Interaction · Disposable Power IO C1 move and Ctrl+S, Edit menu, Ctrl+Z, Ctrl+Y, Ctrl+Z, board then File → Save All. Compare attachment, dirty feedback and clean reopened design across both Linux backends. Quick Access and context routes separate.

### 2026-12-27 · 0.15 M6 · PRJ-001/003/005 and ENV-003

[Contract and references](015-m06.md) · [Recovery checks and independent reviews](../verification/015-m06.md)

- Design · Check path and history equivalence for relative and absolute saves, detect mixed writes on restart, recheck pending retries and refuse stale changes. Reopen both the backed-up editor and externally changed files. Pending work must survive a declined reload.
- Interaction · Compare gear and Tools → Preferences → System → General, defaults, mode changes, disabled checkbox, Cancel, Apply and reopen. On Power IO replace the schematic while clean, dirty and clean with history. Exercise reload prompt, refusal, manual review, backup and restart on X11 and Wayland.

### 2026-12-27 · 0.15 M7 · PRJ-001/002/003/005

[Contract and references](015-m07.md) · [Release matrix, comparisons and limits](../verification/015-m07.md)

- Design · Open edited historical designs with original paths retired. Check dependency refusal and restore, isolated forward save and predecessor, fresh compiled nets, physical layout and manufacturing outputs.
- Interaction · On both Linux desktops open each edited sample, drag C1, close the schematic tab and cancel. Alt+F4 then Escape, undo, revise, Ctrl+S, exit, reopen through Recent Projects and resize. Compare read-only missing-library recovery. Empty workspace X11 exit remains DC-482.

### R15M09

LAY-002/009/011 · [Public sources, scope and expected steps](015-m09.md) · [Evidence](../verification/015-m09.md) · 2026-12-27.

- Design result · Power IO 2→4 reopens with both internal layers. L59 retains its new name on the correct film across disk save and reopen. Physical drill spans and actual plotted copper checked independently on 64 foils. CAM electrical extraction and IPC-2581 retain two-layer limits.
- Interaction · X11 and native Wayland. Design → Layer Stack Manager, Stackup row editing and history, Via Types paging and selection, Save to PCB, close stack tab, Ctrl+S and separate output job decision. Idle Ctrl+L high layer selection and Escape. Physical reach schematic replaces textual inspection alone. Copperfold uses a paged diagram on narrow desktops. Other V08 paths retain prior status. No live comparison.

### R15M10

LAY-005 · DC-506 · [Public sources and contract](015-m10.md) · [Checks](../verification/015-m10.md) · 2026-12-27.

- Design result · Between-stroke pad and via connectivity, local diagnostics and preserved older geometry. Physical Gerber/NC comparison across Direct, Relief and None. KiCad zone windows remain independent.
- Interaction · KWin X11 and native Wayland. Polygon Actions → Properties… and Tools → Polygon Pours → Polygon Manager, hatch opt-in, hover, Solid, Cancel, Apply, shelf and history. REF-104 symmetric diamond reproduced. Local pattern preview and stored setting substitute for vendor preview and advanced option. Alternate creation routes and live repour during routing unverified here.

### 2026-12-27 · 0.15.0 M11 · MEC-001–004

[Placement, constraints and STEP references](015-m11.md) · [Results](../verification/015-m11.md) · DC-159/161.

- Design result · Independent free STEP occurrences and a linked snapshot survive reopen. Case and plug separate by 1 mm despite overlapping boundaries. Exact touch, interference, opposite face and height modes checked. External STEP readback distinguishes three solids from one. No board penetration or exact analytic certification.
- Interaction · KWin X11 and native Wayland. PCB Place → 3D Body…, file picker, Tab, Link to Model, Apply and Resume, Space, X, click, Esc, save and reopen. 3D Models → Enter, changed source, Refresh and Apply. 3 → Checks → Component Clearance…, Apply and Check, witness, undo and redo. Reports → Measure 3D Objects and STEP export. Alternate Active Bar, full panel, scope queries and live DRC tracked in DC-512/513. Face alignment and export variants in DC-160/162. Native Windows and macOS unverified.

### 2026-12-27 · 0.15.0 M12 · ENV-008 and DOC-001/002

[References and contract](015-m12.md) · [Local rehearsal](../verification/015-m12.md) · DC-510.

- Design result · Registered a portable copy, upgraded, rolled back, restored and removed only the retained version. Done preserved the active installation, previous copy when present and original files. Missing project reported separately. Simulated print accepted one unchanged page after rejection and retry.
- Interaction · KWin X11 and native Wayland. Startup and Help → Check for Updates…, Install Copperfold… and Installation & Recovery…. Done after successful completion, Close for later management or failure, Cancel for pending choices. Keyboard, pointer, escape and native close exercised. File → Print… and Ctrl+P with preview and queue feedback. Native Windows and macOS, hosted update and physical device operation unverified.

### 2026-12-27 · 0.15.0 M13 · LAY-004, RUL-005, MFG-001/002

[Release checks](015-m13.md) · [Controls and results](../verification/015-m13.md) · [Tutorial and dialog sources](../verification/015-m13-discovery.md).

- Design result · Packaged Power IO board 46 → 49 → 46. Saved slide moved top Gerber stroke by 1 mm. Other artwork and drill data unchanged. Backup restoration reproduced all eight physical output files. Deleted segment control split +5V into two groups. Undo restored connectivity.
- Interaction · KWin X11 and native Wayland. Page Up twice, select track, Escape, drag, undo and redo, Ctrl+S and reopen. Tools → Design Rule Check → Design Rule Check… and direct Run Design Rule Check. Inspect Messages, double-click, undo and repeat. REF-40 category tree replaced by tabs. At narrow size the last visible row can straddle the scroll boundary. Output generated via CLI on the reopened project. Existing Output Job UI evidence carried forward. No native Windows or Mac gesture claim.

### 2026-12-27 · 0.16.0 M1 · Rev A to Rev B

[Audit](../verification/016-revision-audit.md) · [Public routes and controls](016-m01.md) · [Reviews](../verification/016-m01.md). COL-001–007, SCH-005/013/016, CMP-007/010, RUL-001/003/004/007/008, DOC-001/002/004/005/007/008, MFG-001/003–006.

- Design result · Audit baseline only. Generating Channel Demo and exporting its schematic PDF produced four logical pages, including one Bank page. This does not establish distinct compiled occurrences. Check identities through saved design, reviewed ECO, prints and released assemblies in M2–13.
- Interaction · B1–B6 inventory describes public workflows and local alternatives. No change to the application and no gesture or visual parity credit. Reproduce entry, intermediate states, completion and recovery under the individual contracts.

### 2026-12-27 · 0.16.0 M2 · Sheet numbering

SCH-005/013/016, DOC-001, DC-008/050 · [Altium numbering](https://www.altium.com/documentation/altium-designer/schematic/numbering-sheets) · [N1–5](016-m02.md) · [Evidence](../verification/016-m02.md).

- Design result · Channel Demo retained independent project positions, logical and physical overrides through save and reopen. Independent sibling exchange PDF extraction verified DC-008. See N3–5 tests for traversal, identity and save recovery. Compiled output and cross-references await M3.
- Interaction · KWin X11 and native Wayland. Tools → Annotation opened both tables, Shift and context Edit changed a range, Cancel discarded it, OK persisted custom numbers on Save All. Project Options and sheet dialog reflected the same automatic mode. Projects drag and Undo updated badges. Narrow layout retained actions. Remaining clipboard and alternate keyboard coverage listed in the review.

### 2026-12-27 · 0.16.0 M3 · Physical schematic publication

SCH-005/016, DOC-001/002, MFG-001, DC-050/062/329/447 · [Printed data](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/printed-data) · [Hierarchy](https://www.altium.com/documentation/altium-designer/schematic/multi-sheet-hierarchical-designs) · [P1–4](016-m03.md) · [Acceptance](../verification/016-m03.md).

- Design result · Compared logical and compiled sets for Dual and Channel Demo. Reopened the job, checked saved selections, separate name expansions, printed identifiers, paths, ordinals, bookmarks and destinations. The two-page subset omits Left and links Right to page 2. [Focused regressions](../../crates/eda-engine/tests/physical_prints.rs) and independent omitted, moved, renamed, mixed-case and reordered probes. No claim for a hardware printer.
- Interaction · KWin X11 and native Wayland. Ctrl+P from shared and compiled views, Current versus browsing, Add New Documentation Output, Configure, F9 and re-open. Project Options, Reports and Sheet Actions reached reference controls. Properties eye toggled the annotation. Ctrl+double-click offered choices and Port Actions landed on the parent entry. See review for interaction limits, narrow window and recovery evidence. DC-500 retains multi-sheet symbol scope and conversion.

### 2026-12-27 · 0.16.0 M4 · Portable component batches

CMP-006/007/010 · [Batch editing](https://www.altium.com/documentation/altium-designer/components-libraries/batch-component-editing) · [Item Manager](https://www.altium.com/documentation/altium-designer/schematic/item-manager) · [C1–6](016-m04.md) · [Acceptance](../verification/016-m04.md)

- Design result · Two new 0805, 250 mW definitions retained their respective 10k and 22k values. Both reopened projects contained R51 r2, R52–54 r1 and the original PCB. The reversed diode name control requires affirmative function approval. A stale string and absent approval left history unchanged.
- Interaction · KWin X11 and native Wayland. Components → Component revisions → Shift selection → Edit, filtered multi-cell paste, model drag, invalid cut, Validate, undo, duplicate, cancel and confirmation. Tools → Item Manager scanned the saved directory. Compared affected and locked rows, used Back and rescan, chose one, reviewed and applied. Reversed functions required fresh approval after Back. Advanced filters and managed refresh remain DC-514/515.

### 2026-12-27 · 0.16.0 M5 · Occurrence variants

MFG-003/006 · [Variant Manager](https://www.altium.com/documentation/altium-designer/variant-manager) · [Variants in design](https://www.altium.com/documentation/altium-designer/variants-in-design) · [V1–7](016-m05.md) · [Checks, limitations and review](../verification/016-m05.md)

- Design result · Saved, reopened and generated from both B3 copies. Lite omitted D2 only. Plus chose LED-Amber SKU-1 there and retained LED-Red SKU-0 at D1. Four versus five placements, two Silver versus two Gold overrides. Direct MCP edits kept the PCB unchanged and ECO empty.
- Interaction · KWin X11 and Wayland. C,V, Project and Projects context, Right group, Shift and Ctrl selection, option copy and rename, subscriber review and cancellation, Ctrl+S, compiled cross-probe, hovered toggle, multi-toggle and Undo, selected PCB scope and compact class/document creation. DC-516–519 record remaining differences.

### 2026-12-27 · 0.16.0 M6 · Layer widths

RUL-003 · [Constraint Manager](https://www.altium.com/documentation/altium-designer/sch-pcb/constraint-manager) · [Transfer](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized) · [Scope](016-m06.md) · [Acceptance](../verification/016-m06.md)

- Design result · Power Top .45 left IO_IN explicitly .4 and Bottom .5. Reopened TP4 route measured 157480 ticks and ECO was empty. Partial retry isolated TP99. Wrong board net identity refused.
- Interaction · KWin X11 and native Wayland. Constraint Manager, local override, invalid set correction, ECO validation and execution, Save All, Route menu and Ctrl+W, 3, Shift+W, Tab, Escape and Ctrl+S. Internal layers tested through automation. See DC-520 for limits.

### 2026-12-27 · 0.16.0 M7 · Manufacturing checks

RUL-001/004/007/008 · [Rule sets](https://www.altium.com/documentation/altium-designer/pcb/defining-scoping-managing-design-rules) · [Checker](https://www.altium.com/documentation/altium-designer/pcb/drc/setting-up-running) · [Health](https://www.altium.com/documentation/altium-designer/pcb/health-check-monitor) · [H1–4](016-m07.md) · [Acceptance](../verification/016-m07.md)

- Design result · Bank B mismatch gave two errors then warnings, repaired clean. Forced .25 mm caught only the .20 target under .15 ordinary. Routing retained .20. Repair to .25 and fresh batch after reopen cleared the target. Shelved Face stopped direct and job output. After restore the two desktop jobs matched by foil hash.
- Interaction · KWin X11 and native Wayland. Validate from Project and Projects context, double-click Messages, edit Sheet Entry. Design → Rules, add, priority correction, import preview, stale rejection, disabled and pending deletion, cancel, apply, undo and redo. Tools → Design Rule Check, Batch Used On, testpoint exclusions, report link, Messages, Shift+V on track, waiver and revoke, Properties edit and T,D,R. Board Health, Fix Issues, undo, stale refresh, Gerber warning, F9 and Open PCB Health Check. DC-521/522 limit supported families.

### 2026-12-27 · 0.16.0 M8 · Drawing revision

DOC-004/005/007/008 · [Tutorial](https://www.altium.com/documentation/altium-designer/tutorial/pcb-drawing) · [Dimensions](https://www.altium.com/documentation/altium-designer/draftsman/dimensioning-tolerances) · [Callouts](https://www.altium.com/documentation/altium-designer/draftsman/drawing-annotation) · [Contract](016-m08.md) · [Acceptance](../verification/016-m08.md)

- Design result · Stable hole edit changed Ø2.540 on 6.000 centers to Ø3.810 on 7.000 centers. Scoped refresh preserved sibling bytes. Identical replacement required explicit repair. D2 exclusion left D1 with quantity one. Fresh readers verified saved anchors, print pages and stale refusal.
- Interaction · KWin X11 and native Wayland. New, Save As, edge dimensions, shared callout, duplicate and move view, Tools and context import, Escape, issue selection, handle drag, Properties, Ctrl+Z/Y and Ctrl+P. Repaired in compact panel. Rejected stale submission even after opening destination chooser. No physical printer. See review for substitutions and untested routes.

### 2026-12-27 · 0.16.0 M9 · Independent output jobs

MFG-001 and DOC-008 · [Tutorial](https://www.altium.com/documentation/altium-designer/tutorial/output-documentation-project-release) · [Jobs](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs) · [Contract](016-m09.md) · [Evidence](../verification/016-m09.md)

- Design result · Power IO fabrication remained byte-identical through assembly edits and partial save. Compared separate and combined PDF, changed heading and link order, relocated project and repeated from fresh processes. Confirmed filtered Lite BOM on Dual and mismatch refusal.
- Interaction · KWin X11 and native Wayland. Projects Add New, Save As to subdirectory, tab Close, reopen, F9, double-click Gerber, NC and Pick and Place, enable links, change PDF path, Alt+Enter Report Manager, template, Columns, preview, reset and cancel. Tested at 1280×800 and selected compact states. Project-sourced report with portable JSON layout. Managed templates, other spreadsheet layouts and extended publication remain DC-020/105/376.

### 2026-12-27 · 0.16.0 M10 · Fabrication registration

MFG-005 · [Tutorial](https://www.altium.com/documentation/altium-designer/tutorial/output-documentation-project-release) · [Verification](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/cam/imported-data-verification) · [Contract](016-m10.md) · [Evidence](../verification/016-m10.md)

- Design result · Checked registration, layers, stencil, mask, slots and intentional translation on 24 combinations, independent readback and restoration. KiCad custom origin and two slots matched on relocation.
- Interaction · KWin X11 and native Wayland. Direct and saved setups, occupied destination recovery, F9, Quick Load, Cancel, layer tables, context Isolate and All On, Q, Snap and Shift+M, Locate, malformed reload, correction and refresh. Left did not isolate. Extended plotting, saved CAM editing and navigation remain DC-524–526. No physical fabrication or certification.

### 2026-12-27 · 0.16.0 M11 · Review and recover revisions

COL-001–004 · [Storage Manager](https://www.altium.com/documentation/altium-designer/using-external-version-control/storage-manager-panel) · [Git](https://www.altium.com/documentation/altium-designer/using-external-version-control/git) · [Contract](016-m11.md) · [Evidence](../verification/016-m11.md)

- Design result · Checked Git A/B and local revisions with unsaved D, matched track and C1 against native reads, different top films and constant BOM. Identical bytes with missing context gave zero changes. Restored and reopened A, recovered C and D separately. Stale incoming replacement refused, backups checked, each side completed with both parents.
- Interaction · KWin X11 and native Wayland. Projects file context, Combined/Classic, Ctrl and Shift pairs, context and button, double-click and Open, linked Differences, copy and new-session paste, dirty refusal, Save Copy As, restore cancel/confirm, Ctrl+Z/Y, Save All. Compare Stages, Back, Use ours/theirs, cancel, refresh and external Git finish. Partial local review handoff. Managed discussion and file-scoped VCS remain open.

### 2026-12-27 · 0.16.0 M12 · Checked local delivery

MFG-004, RUL-007/008 · [Local release](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/design-release/local) · [DRC](https://www.altium.com/documentation/altium-designer/pcb/drc/setting-up-running) · [Contract](016-m12.md) · [Evidence](../verification/016-m12.md)

- Design result · Three jobs, four assignments. Base and Lite population, controlled input, linked validation and independent Gerber and drill checks. Rebuilt 31 files twice from isolated Sources. Forced minimum blocked reviewed and bypass paths. Copy and branch changes invalidate review.
- Interaction · KWin X11 and native Wayland. Project menu and project context, Configure, Enter, choose groups and jobs, repair collision, Prepare, Escape and Stop, double-click preview, keep or discard, Release and both bypass actions, Execution Report and Close. Report → antenna → stale warning → rerun. Dedicated tool with inline options and explicit local assignments. Partial. Managed publishing, separate job validation settings and broader provisioning remain open.

### 2026-12-28 · 0.16.0 M13 · Imported board revision

IO-001, SCH-013, LAY-004, COL-001, MFG-004/005 · [KiCad import](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import) · [Contract](016-m13.md) · [Evidence](../verification/016-m13.md) · [Format history](../verification/kicad-format-history.md)

- Design result · CM5 IO and multichannel mixer imported from pinned copies. Verified XML groups, physical placements, drill registration, scoped width change, assembly omission and refit and retained output fields. Historical pairs excluded live edits. Both external projects blocked at release validation. Power IO and Dual delivered original, changed and restored copies. Partial. Glasgow and One-Air-Max stopped at net ties, HackRF at legacy sheet fields. DC-529–536. Source fill equality unverified.
- Interaction · Isolated KWin X11 and native Wayland. File → Import Wizard, Enter, Next, recover missing key with Remove, Back, output tree, layer mapping, reduced frame, save and Finish. Cancel and repeat. Mixer overlapping track, Width, Apply, Save, Undo, Save, reopen. Storage Manager and Releaser context, jobs, preparation, refusal. Fixed misleading pending ECO count. See evidence for substitutions and exit timeouts.

### 2026-12-28 · 0.16.0 M14 · Local qualification

ENV-008, LAY-004, RUL-005, MFG-001/002/004/005 · [Contract](016-m14.md) · [Acceptance](../verification/016-m14.md) · [Tutorial and controls](../verification/016-m14-discovery.md)

- Design result · Fresh Linux package. Power IO 1 mm slide after reopen changed only top copper, original export recovered. Deleted segment produced one +5V split, undo cleared it, 15 checks omitted. Separate saved revision 6 verified 24 released payloads. CM5 C retained one ERC, ten DRC and zero ECO. Both disposable updater profiles retained project bytes through rollback and restore.
- Interaction · KWin X11 and native Wayland. Page Up, slide, undo/redo, active PCB save, reopen, Tools checker, Messages navigation, recovery and Project Releaser review to Execution Report. Startup dismissal, Help update, restart and recovery. Local controls replace managed delivery. Native Windows, macOS, hosted update and alternate save commands untested here.
