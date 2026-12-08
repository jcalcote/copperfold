# Build a logic indicator from a blank project

Logic Light gives an external controller a four-pin header for power, ground, a logic input and an output. A single Schmitt inverter drives the output and an indicator LED through a 1 kΩ resistor. A 100 nF capacitor connects across the inverter's supply. This walkthrough starts with an empty sheet and ends with a routed board, a bill of materials and fabrication files.

## Capture the schematic

1. Launch Copperfold, choose **New Project…**, and enter `LogicLight`. Choose the parent folder and check the displayed project path before clicking **Create**. The project opens on **Sheet1.edasch**.
2. Click **Components** on the right edge. Under **Import Library Part… → Import from File → Open ZIP…**, choose a modern KiCad symbol-and-footprint ZIP for `SN74LVC1G14DBVR`. This run used a designer-downloaded SnapMagic ZIP. Check the pin mapping against the table below. Scroll to **Import into project**, return to **Components**, click **Place**, then click the sheet. Press **Esc** to finish.
   For a first run without a download, place the local `SN74LVC1G17DBVR` buffer instead. Use the same numbered connections below and leave pin 1 (NC) open. With the buffer the LED indicates a high input. With the inverter it indicates a low input.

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

1. On the schematic choose **Design → Update PCB Document**. Read the ECO before executing it. Expect five **Add component** rows and five **Add net** rows. IN and LED_A each have two pads, VCC and OUT have three each, and GND has four. Click **Validate Changes**, **Execute Changes**, then **Close**.
2. On **PCB1.edapcb**, the black area is the board. Drag each footprint from staging onto it. **Fit** at the upper right brings the board and its staged footprints into view. Zoom with **Ctrl + mouse wheel**. Place J1 near an edge, C1 beside U1's supply pins and R1 beside D1. The thin connection lines show what remains to route.
3. Choose **Route → Interactive Routing**. Click a pad, click to fix bends as needed and click the destination pad to finish. During routing, **3** cycles the width source. **Ctrl+click** attempts to finish the connection to an unconnected pad on the active layer. Try the short LED_A connection first. To cross another net on the second layer, start at a top pad, click where you want the via, switch to **Bottom Layer** with the numeric keypad `*`, **Ctrl+Shift+wheel**, or the layer tab below the board and continue to a through-hole pad or a via on the same net. The via and both legs commit together. A right-click drops an unfinished connection. A second right-click exits the tool.
4. Choose **Tools → Design Rule Check**, leave the batch rules checked and click **Run Design Rule Check**. Read **Messages → DRC** and resolve findings. **Reports → Netlist Status** shows the pad and via counts and the routed length on each layer. Click **Save All**.

![Reopened Logic Light PCB showing top and bottom copper, three vias and zero DRC findings](routed.png)

## Generate outputs and check the saved project

1. In **Projects**, right-click **fabrication.edaoutjob** and choose **Open**. Under **Report Outputs**, choose **Add New Report Output → Bill of Materials (CSV)** if it is absent. Check the BOM row to include it in the folder. Leave the six default Gerber layers, **NC Drill Files** and **Design Rules Check** enabled. Click **Save All**.
2. Scroll to **Output Container**, check the destination and click **Generate content**. The generated-file list shows the validation status and links to individual files. Inspect the five BOM entries and the two tool sizes in the drill report.
3. Choose **Project → Close Project**, then reopen **LogicLight.edaproj** from **Recent Projects**. From the schematic choose **Design → Update PCB Document** again. The dialog should say **Schematic and PCB are synchronized** with an empty modifications list.

For the Altium menu paths, shortcuts, mouse targets and remaining differences at each step, see the [interaction audit](interactions.md).

## Verification on Linux, 2026-12-07

The authoring run used a local optimized executable outside the checkout on an isolated X11 display. Automated mouse and keyboard input drove project creation, import, placement, wiring, ECO, routing, checks, saving and output generation through the desktop. Read-only session queries helped locate pins and pads and checked the resulting design. The original root README did not cover footprint assignment, wire-stub termination or mid-route layer changes. The instructions above include those steps. The project reopened from its native files in a separate process with an empty catalog cache and networking disabled. Both the clean PCB check and the empty ECO were observed after reopening.

Gerbonara independently read the six Gerbers and Excellon drill file. The repository's geometry verifier compared the decoded primitives with the saved design at 0.001 mm resolution. It matched 40 top-copper and 16 bottom-copper primitives, 18 top-mask and seven bottom-mask openings, four outline edges, 139 top-legend primitives and seven plated drill hits. Four 1.00 mm holes belong to J1 and three 0.30 mm holes to vias. Following the decoded copper centerlines through plated holes connected all 14 assigned pad centers in the five expected groups. The sizes and SHA-256 hashes of all ten files listed in the output manifest matched. The BOM contains one each of C1, D1, J1, R1 and U1. This run did not include manufacturing or hardware testing.

In a separate desktop run, **Components → Import Library Part… → EasyEDA / LCSC** found `SN74LVC1G14DBVR`. Selecting `C7835`, importing it, placing it and executing the ECO produced a five-land SOT-23-5. This source draws pin 1 as N.C and declares its electrical role unspecified. The file-imported symbol in the routed example leaves land 1 off the schematic.

The initial run required manually assigning starter designators and footprints. In a second blank project on the revised executable, repeated placement produced R1 and R2, and the LED, connector, buffer and capacitor placed as D1, J1, U1 and C1. All six transferred directly. A subsequent ECO added two 16-pin SOICs beside the original six, with both packages visible and individually pickable. [Staging after the second ECO](staging.png)
