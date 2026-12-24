# Build a logic indicator from a blank project

This walkthrough uses 0.11.0 filenames. Older screenshots and downloads use the `eda` prefix in place of `cf`.

Logic Light gives an external controller a four-pin header for power, ground, a logic input and an output. A single Schmitt inverter drives the output and an indicator LED through a 1 kΩ resistor. A 100 nF capacitor connects across the inverter's supply. This walkthrough starts with an empty sheet and ends with a routed board, a bill of materials and fabrication files.

## Capture the schematic

1. Launch Copperfold, choose **New Project…**, select **Copperfold starter · bypass document defaults** and enter `LogicLight`. Choose the parent folder and check the displayed project path before clicking **Create**. The starter opens **Sheet1.cfsch** and supplies the board, libraries and output job. `<Empty>` starts without these documents.
2. Click **Components** on the right edge. Under **Import Library Part… → Import from File → Open File…**, choose a modern KiCad symbol-and-footprint ZIP for `SN74LVC1G14DBVR`. This run used a designer-downloaded SnapMagic ZIP. Check the pin mapping against the table below. Scroll or enlarge the preview to reach **Import into project**, return to **Components**, click **Place**, then click the sheet. Press **Esc** to finish.
   For a first run without a download, place the local `SN74LVC1G17DBVR` buffer instead. Use the same numbered connections below and leave pin 1 (NC) open. With the buffer the LED indicates a high input. With the inverter it indicates a low input.

   For the EasyEDA / LCSC **C7835** alternative, check the pin roles before placement. Its **N.C** pin 1 came in as required and passive. After confirming the pinout, select the imported part in **Components → Edit Library Parts… → Pins**. Set only pin 1 to **NoConnect**, click **Apply library changes**, then place it and leave pin 1 unwired.

3. In the same panel search the local component names in the table. Click each result, check the footprint shown, choose **Place**, click the sheet and finish placement. Leave space to wire between pins. Double-click a component to inspect its designator, value and footprint in **Properties**. For an older project's starter library, use the table to set missing designators or footprints, then click **Apply Properties**.

| Part | Search for | Footprint in the walkthrough |
| --- | --- | --- |
| U1 | SN74LVC1G14DBVR | SOT95P280X145-5N |
| R1 | 1k | R_0603 |
| D1 | LED | LED_0603 |
| C1 | 0.1uF 10V | C_0603 |
| J1 | POWER IO | HDR_4P_2.54_THT |

| Net | Schematic pins |
| --- | --- |
| VCC | J1.1, U1.5 (VCC), C1.1 |
| GND | J1.2, U1.3 (GND), C1.2, D1.1 (K) |
| IN | J1.3, U1.2 (A) |
| OUT | J1.4, U1.4 (Y), R1.1 |
| LED_A | R1.2, D1.2 (A) |

4. Choose **Place → Wire** or press **Ctrl+W**. For example, click R1.2, then D1.2. The wire finishes at the pin. To draw a short stub, click the pin, click an empty point for the end, then right-click or press **Esc** to finish that wire. Repeat to leave Wire. **Enter** at the cursor anchors the same point as a click. **Backspace** or **Delete** removes the last segment before finishing.
5. Use **Place → Net Label** to connect separated stubs by name. With the pointer over the sheet, press **Tab**. Enter **Net Name** in Properties, click **Resume Placement**, then click each matching wire. Repeat for each net. The four-pin inverter symbol in this download maps to five physical lands. Land 1 has no schematic net.
6. Click **Save All**, then **Project → Validate PCB Project**. The status bar gives the finding count. Errors open **Messages** automatically. The completed sheet below produced zero violations.

![Logic Light schematic showing the header, labeled wires, inverter, resistor, LED and bypass capacitor](schematic.png)

## Place and route the board

1. On the schematic choose **Design → Update PCB Document PCB1.cfpcb**. Read the ECO before executing it. Expect five **Add component** rows and five **Add net** rows. IN and LED_A each have two pads, VCC and OUT have three each, and GND has four. Click **Validate Changes**, **Execute Changes**, then **Close**.
2. On **PCB1.cfpcb**, the black area is the board. Drag each footprint from staging onto it. **Fit** at the upper right brings the board and its staged footprints into view. Zoom with **Ctrl + mouse wheel**. Place J1 near an edge, C1 beside U1's supply pins and R1 beside D1. The thin connection lines show what remains to route.
3. Choose **Route → Interactive Routing**. Click a pad, click to fix bends as needed and click the destination pad to finish. During routing, **3** cycles the width source. **Ctrl+click** attempts to finish the connection to an unconnected pad on the active layer. Try the short LED_A connection first. To cross another net on the second layer, start at a top pad, switch to **Bottom Layer** with the numeric keypad `*`, **Ctrl+Shift+wheel**, or the layer tab below the board. Click to place the via and continue to a through-hole pad or a via on the same net. To return to Top, first anchor a bottom segment, switch layers again and click to place the second via. A right-click drops the current preview. Placed runs can remain, so use Undo to remove them. A second right-click exits the tool.
4. Choose **Tools → Design Rule Check**, leave the batch rules checked and click **Run Design Rule Check**. Read **Messages → DRC** and resolve findings. **Reports → Netlist Status** shows the pad and via counts and the routed length on each layer. Click **Save All**.

![Reopened Logic Light PCB showing top and bottom copper, three vias and zero DRC findings](routed.png)

## Generate outputs and check the saved project

1. In **Projects**, right-click **fabrication.cfoutjob** and choose **Open**. Under **Report Outputs**, choose **Add New Report Output → Bill of Materials · Project (per board)** if it is absent. Check the BOM row to include it in the folder. Leave the six default Gerber layers, **NC Drill Files** and **Design Rules Check** enabled. Click **Save All**.
2. Under **Folder Structure · planned contents**, check the destination and click **Generate content**. The generated-file list shows the validation status and links to individual files. Inspect the five BOM entries and the two tool sizes in the drill report. For placement data, choose **Add New Assembly Output → Pick and Place**, enable that row, save and generate again. Inspect the new destination shown under **Generated Files**.
3. Choose **Project → Close Project**, then reopen **LogicLight.cfproj** from **Recent Projects**. From the schematic choose **Design → Update PCB Document PCB1.cfpcb** again. The dialog should say **No differences in supported ECO comparisons.** with an empty modifications list.

For the Altium menu paths, shortcuts, mouse targets and remaining differences at each step, see the [interaction audit](interactions.md).

## Verification on Linux, 2026-12-07

The authoring run used a local optimized executable outside the checkout on an isolated X11 display. Automated mouse and keyboard input drove project creation, import, placement, wiring, ECO, routing, checks, saving and output generation through the desktop. Read-only session queries helped locate pins and pads and checked the resulting design. The original root README did not cover footprint assignment, wire-stub termination or mid-route layer changes. The instructions above include those steps. The project reopened from its native files in a separate process with an empty catalog cache and networking disabled. Both the clean PCB check and the empty ECO were observed after reopening.

Gerbonara independently read the six Gerbers and Excellon drill file. The repository's geometry verifier compared the decoded primitives with the saved design at 0.001 mm resolution. It matched 40 top-copper and 16 bottom-copper primitives, 18 top-mask and seven bottom-mask openings, four outline edges, 139 top-legend primitives and seven plated drill hits. Four 1.00 mm holes belong to J1 and three 0.30 mm holes to vias. Following the decoded copper centerlines through plated holes connected all 14 assigned pad centers in the five expected groups. The sizes and SHA-256 hashes of all ten files listed in the output manifest matched. The BOM contains one each of C1, D1, J1, R1 and U1. This run did not include manufacturing or hardware testing.

In a separate desktop run, **Components → Import Library Part… → EasyEDA / LCSC** found `SN74LVC1G14DBVR`. Selecting `C7835`, importing it, placing it and executing the ECO produced a five-land SOT-23-5. This source draws pin 1 as N.C and declares its electrical role unspecified. The file-imported symbol in the routed example leaves land 1 off the schematic.

The initial run required manually assigning starter designators and footprints. In a second blank project on the revised executable, repeated placement produced R1 and R2, and the LED, connector, buffer and capacitor placed as D1, J1, U1 and C1. All six transferred directly. A subsequent ECO added two 16-pin SOICs beside the original six, with both packages visible and individually pickable. [Staging after the second ECO](staging.png)

## R15 Linux rerun · 2026-12-21

[D5 and D6](../../specs/retro-15-reconciliation.md) on 57d94ea, Linux X11, isolated KDE desktop, 2200 × 1200, XTest mouse and keyboard. Primary construction used the debug desktop. Offline reopening and the separate alternate used the packaged executable. Both projects, input archive and supplier cache stayed outside the repository. The [interaction audit](interactions.md) describes the older build. The observations below update the thirteen steps in order. Public targets and dates are in the [R15 contract](../../specs/retro-15-reconciliation.md#public-reference-sequence--2026-12-21).

### D5 · Capture and transfer

- **Capture 1–3.** Started without arguments. New Project → starter, checked the displayed LogicLight destination and created it. Right-edge Components → Import Library Part → Import from File → Open File, selected the designer's ZIP, enlarged the preview and checked A=2, GND=3, Y=4, VCC=5 and the missing schematic pin 1 notice. Imported and used Place, click, Esc. Selected the four starter footprints above. Used result context → Place on R1, Place on D1, double-click on C1 and drag to sheet on J1. Click the sheet to finish if the drag leaves a preview. Double-clicked U1 and inspected Properties. Tried Space, Shift+Space and X/Y in pairs, Tab selected D1 and the on-sheet Resume returned to placement. Rotated D1 so pin 2 faced R1. On the alternate, used File → New → Project, Panels → Components and repeated placement of R2/R3 followed by two undos.
- **Capture 4–5.** Main Place → Wire joined R1.2 to D1.2. Ctrl+W, Enter at J1.1 and a free endpoint, extra bend, Backspace, Esc retained the stub. Canvas context → Place → Wire, clicks from J1.2, Delete on an extra bend and right-click retained the other. Repeating each finish exited. Undid and redid the pair. Used P,W on remaining stubs, verified repeated Esc after anchoring, and the Wire toolbar on the alternate. Space and Shift+Space were exercised separately on a cancelled preview, including a diagonal mode. P,N → Tab selected the name, typing replaced it. Used canvas Resume for VCC and Place → Net Label with Properties Resume Placement for GND. Placed each other name on its wires. The resulting groups matched every pin in the table.
- **Capture 6.** Ctrl+S then Save All. Deleted C1.1's wire. Project → Validate PCB Project opened Messages with a floating VCC label and unconnected C1.1. Double-clicking the latter centered C1. Undid the deletion after the partial ECO exercise below. Projects → Validate Project and root context → Validate PCB Project returned zero findings with four rules omitted. Save All.
- **Board 1.** Design → Update PCB Document PCB1.edapcb. With C1 disconnected, disabling U1 alone still left five valid rows. Execute applied those five and explicitly reported four pending and one skipped. Closed and undid that partial selection before repairing C1. On the repaired sheet, disabled all component additions. Validate showed five failed dependencies and five skipped additions. Execute made no changes. Closed and retried with all ten enabled. Validate and Execute showed Pass and Done on five components and five nets, matching the table. Close showed all five packages staged to the right.
- **Alternate source.** EasyEDA / LCSC search for SN74LVC1G14DBVR returned six devices. C7835 gave SOT-23-5, pin 1 N.C and a warning about passive checks for unspecified roles. Repeated all five parts and nets, leaving pin 1 open. At fit zoom close pin spacing attracted a stub to its neighbor. Undid and zoomed in before anchoring the four stubs. ERC flagged U1.1 as required. Editing the pin type while placed was rejected. Removed U1, set its project library pin 1 to NoConnect and reapplied. Replaced on the stubs, restored U1 from U2 through Properties → Apply Properties and repeated the ten-row transfer. Close Project → Save All → OK, Recent, clean ERC, empty ECO and the same five pad groups with land 1 isolated. This source was checked through transfer only.

### D5 · Placement, routing and checks

- **Board 2.** Used Fit, Ctrl+wheel and Ctrl+PgDn (Fit All Objects). Also used View → Fit Document on the alternate. Dragged J1 by pad 4 and undid. Repeated from the body near pad 4. Both pickups put the same land at the snapped destination. Placed the four other parts, rotated D1 during drag with Space twice and followed the connection lines.
- **Board 3.** Route → Interactive Routing and Ctrl+W. Tried Space, Shift+Space, Shift+R, Ctrl+W, Tab and canvas Resume, Backspace and two right-clicks. Shift+F1 → Cycle track width returned to routing. On R1.2 used 3 then Ctrl+click short of D1.2. The straight LED_A completed. Undid and routed manually. Keypad * armed the first via. Clicked to place, anchored the bottom run, used Ctrl+Shift+wheel to return to Top, placed the second via and finished at D1.2. Used the Bottom tab for VCC. Additional anchored segments needed separate undos. The [XTest double step](../retro-03-navigation.md) required separating synthetic wheel press and release. Physical wheel cadence remains unverified. Reopened, used the routing toolbar on an OUT trace and Ctrl+W on J1.4, cancelled each preview and exited.
- **Board 4.** Tools → Design Rule Check → Run Design Rule Check, zero violations, 21 disabled or unavailable. Deleted the long bottom LED_A segment. Under Electrical disabled unrouted. Partial DRC reported 22 omitted and two antenna findings. Restoring the check added the disconnected LED_A groups. Double-clicked that message to locate the break. Routed from the via to the remaining segment, undid, redid and reran from Messages, zero violations. Reports → Netlist Status showed two LED_A pads, two vias, 7.300 mm Top and 3.500 mm Bottom, 10.800 mm total. Switched units to read 425.196 mil. HTML written under Reports. Save All.

### D6 · Outputs and restart

- **Outputs 1–2.** Right-clicked the starter job → Open. Added the per-board BOM, initially unchecked, enabled it, saved and generated. Default films, plated drill, drill report, DRC and BOM made ten listed files. Adding and enabling Pick and Place gave eleven. Generated Files reported validation passed, DRC passed, ERC not checked by this job and five missing approved part choices. ERC ran separately. Also generated with Consolidated BOM enabled, giving twelve files. Cancel in root context Close Project kept the dirty job. Save None → OK discarded that extra row.
- **Output 3.** Project → Close Project, Recent Projects, Validate Project, Design → Update PCB Document, no differences and no rows. Regenerated the eleven-file set. Restarted with a fresh cache in an isolated network namespace, reopened via Recent and regenerated again. External CLI attachment across network namespaces failed. After desktop exit the offline packaged CLI reported zero ERC and DRC findings and zero ECO rows. The saved board reference was identical across restart.
- **Independent checks.** Used the engine's cam_reference example on saved files and [Gerbonara comparison](../../../scripts/power_io_cam.py) at 0.001 mm. Each generation matched 41 top and 22 bottom copper primitives, 21 top and ten bottom mask openings, four outline edges, 139 legend primitives and ten plated hits. Drill report matched six 0.300 mm vias and four 1.000 mm J1 holes. Separately joined decoded line endpoints per layer at micron resolution and linked the two layers at every plated center. Grouping transformed pad centers by connected set recovered precisely the five table rows plus U1.1 alone. Verified every listed size and SHA-256, passed DRC with empty findings, five single-quantity BOM rows and each enabled placement row's designator, reference coordinates, rotation and side. No fabrication or hardware testing.

### D4 control and D5 follow-ups · 2026-12-21

**Local file control.** The primary run used the designer-supplied SnapMagic SN74LVC1G14DBVR.zip with permission for local testing only. It was read through a temporary link. Neither the archive nor any derived supplier asset is distributed here. The import preview, U1 placement, transfer, saved pad map, empty-cache offline reopening and independent decoding above establish the local file path through persistence. This control does not exercise online search or establish rights to redistribute the model.

**Second starter project.** Repeated the [tagged extension](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/verification/logic-light/README.md) on the packaged Linux desktop. Used one 1k Place for R1 and R2, then LED, POWER IO, 0.1uF 10V and the built-in SN74LVC1G17DBVR. Design → Update PCB Document gave six Pass/Done additions. Saved and captured the board reference. For the unspecified SOICs, made a disposable ZIP from the installed KiCad 10 74xx library's 74HC138 and Package_SO SOIC-16_3.9x9.9mm_P1.27mm, assigning that footprint in the temporary symbol. The external STEP reference was unavailable. Imported through Components → Import from File, used repeated Place and executed the two-row ECO. U2 and U3 appeared separately to the right of the six, each with two rows of eight lands. Dragged each by its first pad, observed “Placed U3” and “Placed U2” respectively and undid each independently. Save All before the drags, exit after undo and fresh offline packaged CLI comparison gave no ECO rows. The saved reference retained the original six components and 17 pads exactly and added 32 pads. This unwired staging exercise makes no ERC or routing claim.

**[Tagged pause gestures](https://github.com/jcalcote/copperfold/blob/v0.1.0/docs/specs/workflow-matrix.md#L463-L474).** Repeated on a separate copy of packaged routed Power IO, same Linux display.

1. Components → 1k → Place, Space, Tab, replaced Value with 22k, canvas Resume, click, Esc. Horizontal R2 showed 22k. Undo removed it.
2. P,W, anchor, Tab, Vertical first, click empty canvas and Backspace while paused, Esc to resume. One Enter fixed only the vertical leg in the current look-ahead mode. Repeated with a second Enter to fix the horizontal leg. Esc twice and Undo removed the L. Active Bar Wire placed a straight stub. Clicked the check mark, then the repositioned X to exit. One Undo removed it.
3. Dragged J1 by the upper pad, pressed Tab, released while paused, cleared Drag connected tracks, used Rotate 90°, Esc and clicked. The footprint became horizontal, status read “Placed J1” and Undo returned it to its tracks. Also paused by Shift+F1 → Edit move properties, used the canvas Resume and undid placement.
4. Ctrl+W, J1 GND pad, anchor, Tab, changed Walkaround Obstacles to Stop At First Obstacle, Esc, Backspace, click a new bend and Enter. Top copper remained after starting another connection and pressing Esc twice. DRC identified the new open-ended GND stub. Undo removed it, with zero DRC and ERC findings and an empty ECO.

Linux only. Pointer relocation from search results, complete keyboard traversal, cursor artwork, other help actions beyond the width and move controls were not independently repeated here. No live Altium comparison.
