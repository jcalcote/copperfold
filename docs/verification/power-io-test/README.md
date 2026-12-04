# Power IO probe and inspection workflows

## Linux desktop verification, 2026-12-03

On a disposable copy of the routed Power IO board, opened the PCB and chose Tools → Testpoint Manager. Assign Listed on the fabrication top face assigned points on seven of seven nets. Selected +5 V and located the assigned J2-1 pad in the PCB. Switched to the assembly bottom face and assigned six of seven nets. LED_A has no eligible bottom-side site. Save All persisted the assignments. Enabled both testpoint CSVs in the fabrication OutJob and generated the package through the desktop. The CSVs contained seven top entries and six bottom entries. Both listed J2-1 at (45.999999, 23.000000) mm.

![Linux desktop after fabrication assignment](testpoint-manager.png)

Engine regression coverage exercises inaccessible sites, scoped clearing, tentative edits with unknown IDs, native PCB round trips, and explicit component-side access for TP2-1. Physical probe clearance to assembled bodies and fixture qualification remain open.

## Selection queries

Reopened the saved routed board in a fresh Linux desktop session. In Panels → PCB Filter, applied and favorited `IsFabTestpoint`. List Matches selected seven physical lands and opened PCB List on the selected set. The entries agreed with the fabrication CSV. In SCH Filter, the Connectors helper populated `IsPart And Designator Like 'J*'`. Applying it highlighted J1, J2 and J3 together. The automated engine regression additionally compares through-hole predicates, existence on a layer versus ownership, dimensional comparisons, boolean precedence, stage-specific flags and syntax errors.

![Seven listed fabrication points in the routed PCB](probe-list.png)

## Placement edits

PCB Filter selected all 17 components. Edit → Align → Align to Grid previewed destinations and moved them in one desktop transaction with Drag connected tracks enabled. DRC returned zero findings at revision 1. Undo restored placement. On the schematic the C2-only grid alignment retained zero ERC findings at revision 3. Next, PCB Filter selected TP1–TP5. Distribute Horizontally held TP1 and TP5 fixed. Moving the three intermediate components with attached copper hit clearance and left revision 4 intact. Clearing Drag connected tracks applied the placement at revision 5. Undo restored the original routed layout at revision 6.

![Distribution halted by an attached-track clearance check](blocked-alignment.png)

## Fabrication inspection and independent readback

Enabled top and bottom drawings, the guide, the hit list in mils and the electrical netlist in the running Linux desktop. The bottom preview mirrored the drill pattern. Selecting a tool exposed its hits, and clicking a hit opened the PCB at the hole. Added a 3.2 mm nonplated mounting hole at (4, 4) mm on the disposable board, saved it and generated the package.

Gerbonara 1.6.3 decoded 43 electrical records. A separate comparison against the native board checked net, component, pin, layer, XY, land dimensions and hole size. Independently parsed NC hits matched the 20 entries in the coordinate list, both SVG drawings and the guide. The CLI and MCP regenerated all 18 files, including the manifest, byte for byte in the same session. The checked release and its native sources are in [probe-release.zip](probe-release.zip). Extract it and run `scripts/verify_drill_release.py power_io.edaproj outputs` with Gerbonara installed. Machine execution remains unverified.

![Bottom-side drill review and selected tool](drill-bottom.png)

## Probe-rule ECO and repair

In the Linux desktop, set minimum fabrication probe spacing to 1 mm and the +5 V minimum to two physical sites. The manager opened an ECO with two ready rule rows. Validate and Execute transferred both to the PCB. The attached session found exactly one violation at revision 3. The manager showed +5 V at 1/2. Assign Net chose a second eligible site and DRC returned zero findings at revision 4. Show on PCB exposed all eight fabrication assignments on the top face. Save All persisted the rules and assignments.

![Fabrication sites on the active copper face](fabrication-overlay.png)

Engine tests exercise a default requirement with a net override, double-sided counting, prohibition and inheritance, stage isolation, mask contraction, size, grid, edge, pad/via type and same-face spacing restrictions.
