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

Gerbonara 1.6.3 decoded 43 electrical records. A separate comparison against the native board checked net, component, pin, layer, XY, land dimensions and hole size. Independently parsed NC hits matched the 20 entries in the coordinate list, both SVG drawings and the guide. The CLI and MCP regenerated all 18 files, including the manifest, byte for byte in the same session. The checked release and its native sources are in [probe-release.zip](probe-release.zip). Extract it and run `python3 scripts/verify_drill_release.py /path/to/extracted/power_io.edaproj /path/to/extracted/outputs` from the repository root with Gerbonara installed. Machine execution remains unverified.

![Bottom-side drill review and selected tool](drill-bottom.png)

## Probe-rule ECO and repair

In the Linux desktop, set minimum fabrication probe spacing to 1 mm and the +5 V minimum to two physical sites. The manager opened an ECO with two ready rule rows. Validate and Execute transferred both to the PCB. The attached session found exactly one violation at revision 3. The manager showed +5 V at 1/2. Assign Net chose a second eligible site and DRC returned zero findings at revision 4. Show on PCB exposed all eight fabrication assignments on the top face. Save All persisted the rules and assignments.

![Fabrication sites on the active copper face](fabrication-overlay.png)

Engine tests exercise a default requirement with a net override, double-sided counting, prohibition and inheritance, stage isolation, mask contraction, size, grid, edge, pad/via type and same-face spacing restrictions.

## Reviewed release and direct report

After reopening the native board, chose File → Fabrication Outputs → Test Point Report. Filtering to J2 displayed one of eight assignments. Switching to mils and copying the displayed CSV placed exactly J2-1 and its header on the X11 clipboard. The row located the same pad on the top copper layer. The saved report lists J2-1 and J3-1 as distinct +5V contacts. The assembly report retains six bottom contacts. Assembly LED_A remains uncovered and carries no mandatory usage rule. Board DRC reports zero findings.

The final OutJob included testpoint coverage. All 19 files including the manifest were identical across the Linux desktop, CLI and stdio MCP in the same session. The archived native project can be opened directly. To inspect the evidence independently, extract the archive and run the following from the repository root, supplying the extraction directory. The Python verifier uses Gerbonara 1.6.3. It checks the electrical netlist, drill outputs, both assignment CSVs, each stage’s per-net coverage, and artifact sizes and hashes. The archived manifest identifies the generating session. A later session gets a fresh revision token. [Reviewed native project and outputs](reviewed-release.zip)

```sh
python3 scripts/verify_drill_release.py /path/to/extracted/power_io.edaproj /path/to/extracted/outputs
```

![Fabrication report filtered to J2 in mils](filtered-mil-report.png)

A separate real stdio MCP run on a fresh routed fixture set a probe style and +5V usage requirement, transferred both through an ECO, and allocated two contacts. The filter and report returned the same two physical IDs. Clearing with an old revision failed. Removing one site with the current revision and reopening from the CLI yielded exactly one saved site.

## Milestones and evidence

Numbers refer to this batch. Desktop observations use the Linux build on a virtual X11 display. Engine checks use the routed project or controlled edits to a copy. Independent release checks read the emitted files.

| # | Workflow | Evidence |
| ---: | --- | --- |
| 1 | Nominate or remove a fabrication contact on one pad or via face | Engine assignment, tenting and removal regression |
| 2 | Declare a pad probe-accessible on the component side after assembly | TP2-1 refused before declaration and accepted afterward, native round trip |
| 3 | Plan top fabrication coverage across all routed nets | Desktop Assign Listed covered 7/7 |
| 4 | Plan bottom assembly coverage on the same board | Desktop covered 6/7 and identified LED_A |
| 5 | Clear or replenish just the listed nets in one stage | Engine scoped-clear and idempotent allocation checks |
| 6 | Locate a prospective or assigned site from its net | Desktop manager located J2-1 on +5V |
| 7 | Diagnose an assignment invalidated by a board change | Engine located a newly tented via in DRC and cleared its finding after removal |
| 8 | Reopen and release independent fabrication and assembly lists | Saved flags, reopened desktop, two stage CSVs with native site IDs |
| 9 | Find schematic objects by kind and designator | Desktop selected J1–J3 and engine queried labels and junctions |
| 10 | Combine PCB object and net predicates with boolean expressions | Engine compared GND tracks, vias, intersections and complements |
| 11 | Distinguish objects owned by a layer from contacts present on it | J3 through pads verified with both layer predicates |
| 12 | Select contacts of a named component | Engine returned all four J3 lands |
| 13 | Inspect track width and drill diameter in engineering units | Engine compared mm and mil widths and identified drilled pads |
| 14 | Find assigned probe sites by stage and face | Desktop fabrication query and engine assembly-bottom via query |
| 15 | Hand query matches to the editable object list | Desktop PCB List showed the seven selected fabrication lands |
| 16 | Build an expression from editor context | Desktop Connectors helper produced the schematic selection |
| 17 | Reuse an editor’s previous expressions and favorites | Saved Linux preferences retained PCB favorite and separate editor histories |
| 18 | Query a document remotely with revision-bound results | Interactive session CLI and stdio MCP returned the matching IDs |
| 19 | Align board component edges after rotation or side flipping | Regression combined a left-edge and far-edge alignment on asymmetric geometry |
| 20 | Align component centers to a chosen reference | Engine fixed the reference center through the edit |
| 21 | Distribute parts with equal edge gaps | Engine checked middle placement and fixed extremes, desktop previewed TP1–TP5 |
| 22 | Review and combine placement adjustments on both axes | Desktop coordinate preview and combined two-axis regression |
| 23 | Snap a PCB component group while carrying attached copper | Desktop moved 17 components, clean DRC |
| 24 | Snap a schematic selection while preserving connectivity | Desktop snapped C2, clean ERC |
| 25 | Recover from a blocked distribution | Desktop clearance rejection kept the revision intact and allowed retry |
| 26 | Move placement independently of copper and undo the entire group | Placement-only retry moved three probes, one Undo restored their positions |
| 27 | Prepare a keyed top drill drawing and tool table | Archived SVG shares tool numbers and locations with decoded NC |
| 28 | Inspect the bottom-side drill pattern | Desktop preview and independent mirror comparison |
| 29 | Release a crosshair drill guide | Independent verifier compared every mark with NC and the top drawing |
| 30 | Select a drill tool and locate a particular hit | Desktop drill review opened the PCB at the picked hole |
| 31 | Isolate a drill program while preserving its tool identity | Added a 3.2 mm nonplated hole, regression filtered out plated tools |
| 32 | Review the sequenced drill coordinate list in engineering units | Desktop released in mils, independent NC comparison matched all 20 hits |
| 33 | Release a bare-board electrical-test netlist | Independent decoder matched 43 pad and via records |
| 34 | Include or omit N/C pads for electrical test | Engine verified N/C assignment and the reduced record count |
| 35 | Preserve distinct long net names and reject lossy electrical-test fields | Engine exercised two aliases, unrepresentable pin number and ambiguous whitespace |
| 36 | Reproduce drill and electrical data from different front ends | Initial 18-file package matched across desktop, CLI and MCP |
| 37 | Set per-project and per-net minimum contact counts | Engine checked default and override, desktop set two sites on +5V |
| 38 | Prohibit probing a net, then restore inheritance | Engine verified prohibited, cleared and inherited states |
| 39 | Count independent physical contacts across faces | Regression covered a single site marked on both faces |
| 40 | Apply exposed-land and maximum drill size limits | Engine manual and automatic eligibility checks |
| 41 | Screen placements for fixture grid and board-edge clearance | Engine verified off-grid and edge exclusion reasons |
| 42 | Enforce spacing between probes on the same fixture face | Desktop set 1 mm spacing, engine checked blocked candidates |
| 43 | Restrict probe faces and site types and prefer pads or vias | Engine checked excluded face/type and via-first selection |
| 44 | Review a probe policy change before transferring it to the board | Desktop validated and executed both ECO rows |
| 45 | Repair a required net with too few sites and rerun DRC | Desktop Assign Net raised +5V from 1/2 to 2/2, DRC cleared |
| 46 | Show the assigned stage contacts directly on board copper | Desktop overlay showed eight top contacts |
| 47 | Release required, uncovered and illegal counts alongside assignments | Independent CSV readback checked all 14 stage/net rows |
| 48 | Open a direct stage report and narrow it for inspection | Reopened desktop filtered fabrication to one J2 row in mils |
| 49 | Copy displayed report rows into another application and cross-probe a row | External X11 clipboard reader saw one J2-1 row, and the row located the top land |
| 50 | Reopen and reproduce the reviewed electrical-test package | Native project, 19 identical files across three adapters, independent archive readback |

Physical tester execution, assembled-component clearance, native Windows/macOS interaction, and experiential comparison with Altium remain unverified.
