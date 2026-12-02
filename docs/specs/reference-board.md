# Power and I/O reference board: first slice

**Status:** Proposed software acceptance fixture  
**Checked:** 2026-11-29
**Purpose:** Exercise the Altium Designer clone's supported journey from schematic capture through ECO, placement, manual routing, checks, save/reopen, and fabrication output. The implementation team owns this fixture. It is not a production-ready circuit or a request for the author to design a PCB.

## Electrical envelope and evidence

Use a current-limited 12 V nominal bench source. The 5 V output is a low-current demonstration rail, limited in fixture tests to 20 mA external load. `IO_IN` is a 0–5 V logic input; `IO_OUT` is a buffered 0–5 V logic output with only a high-impedance test load. No test energizes a manufactured board. The fuse and TVS exercise schematic/PCB component types; this fixture makes no surge, safety, or thermal certification claim.

The implementation team selected these parts from manufacturer documents: [TI LM340/LM7805 family datasheet](https://www.ti.com/lit/ds/symlink/lm340.pdf), [TI SN74LVC1G17 datasheet](https://www.ti.com/lit/ds/symlink/sn74lvc1g17.pdf), [Littelfuse 1206L PTC datasheet](https://www.littelfuse.com/assetdocs/littelfuse-ptc-1206l-datasheet?assetguid=2b6a1515-d4ee-4c83-8bd4-152b4901b8f5), and [Diodes Incorporated SMAJ15A product/datasheet](https://www.diodes.com/part/view/SMAJ15A). The regulator's first-slice input/output bypass values are 0.22 µF and 0.1 µF, following the TI typical application. The buffer is a 5 V capable noninverting Schmitt trigger. The PTC's 0.1 A hold rating is at 20 °C and derates with temperature; its exact protection behavior is outside software acceptance.

## Components and library bindings

The fixture's symbol and footprint libraries are project-owned. The electrical part number and package pin numbering come from the cited datasheets; pad sizes and courtyard graphics below are **software test geometry**, subject to a separate manufacturing footprint review before real fabrication.

| Designator | Item/value | Library footprint | Schematic pin → footprint pad |
| --- | --- | --- | --- |
| J1 | 12 V input, 2-pin header | `HDR_2P_2.54_THT` | 1→1, 2→2 |
| F1 | Littelfuse `1206L010/30` PTC | `PTC_1206` | 1→1, 2→2 |
| D1 | Diodes Inc `SMAJ15A` TVS | `SMA_DO214AC` | cathode 1→1, anode 2→2 |
| U1 | TI `LM7805CT/NOPB`, TO-220/NDE | `TO220_3_THT` | input 1→1, ground 2→2, output 3→3 |
| C1 | 0.22 µF ceramic, ≥35 V | `C_0603` | 1→1, 2→2 |
| C2, C3 | 0.1 µF ceramic, ≥10 V | `C_0603` | 1→1, 2→2 |
| R1 | 1 kΩ, 0603 | `R_0603` | 1→1, 2→2 |
| D2 | 5 V indicator LED, 0603 | `LED_0603` | cathode 1→1, anode 2→2 |
| U2 | TI `SN74LVC1G17DBVR`, SOT-23-5/DBV | `SOT23_5` | NC 1→1, input A 2→2, ground 3→3, output Y 4→4, VCC 5→5 |
| J2 | 5 V output, 2-pin header | `HDR_2P_2.54_THT` | 1→1, 2→2 |
| J3 | Power and I/O, 4-pin header | `HDR_4P_2.54_THT` | 1→1, 2→2, 3→3, 4→4 |
| TP1–TP5 | Surface test pad | `TP_1P0_SMD` | 1→1 |

U2 pin 1 is marked `no_connect`; its physical pad remains in the footprint but has no net. The other U2 pins and all connector pins are required. Passive parts use passive pin types; U1 pin 3 is `power_output`, U2 pin 4 is `output`, and supply pins are `power_input` where applicable. The fixture symbol library defines these types explicitly. Include separate synthetic three-pin mapping tests for a transistor-style `1/2/3` symbol and footprint; they are **not** placed on this board.

## Netlist oracle

| Net | Pin membership |
| --- | --- |
| `VIN12` | J1.1, F1.1 |
| `VIN_FUSED` | F1.2, D1.1, U1.1, C1.1, TP1.1 |
| `+5V` | U1.3, C2.1, C3.1, R1.1, U2.5, J2.1, J3.1, TP2.1 |
| `GND` | J1.2, D1.2, U1.2, C1.2, C2.2, C3.2, D2.1, U2.3, J2.2, J3.2, TP3.1 |
| `LED_A` | R1.2, D2.2 |
| `IO_IN` | J3.3, U2.2, TP4.1 |
| `IO_OUT` | U2.4, J3.4, TP5.1 |

The checker must derive this graph from wires, junctions, labels, and pins; the table is an acceptance oracle, not a second authoritative netlist in the saved project. The schematic draws the input protection before the regulator, the indicator across the regulated rail, and the buffer between I/O input and output. TP1 is on the **fused** input. No unused pin is silently connected to ground.

## Schematic layout reference

The checked-in schematic places J1, F1, U1, and J2 along a left-to-right power path, with protection and bypass branches below it and the I/O buffer in a lower block. Wires use horizontal and vertical segments; short named power and ground connections avoid long crossing lines. This is the project's concrete arrangement of the fixture, not a claim that Altium automatically places these components. Altium's [schematic editing documentation](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques) says connected wiring defaults to 90-degree angles when Drag Orthogonal is enabled. Altium's [schematic readability guidance](https://resources.altium.com/p/creating-elegant-and-readable-schematics) recommends left-to-right input/output flow and local named power connections. Both references were checked 2026-11-29. The component coordinates and branch placement are engineering choices derived from those principles; their electrical graph is verified against the oracle above.

## Board and routing fixture

The board is a 50 × 30 mm rectangle with origin at its lower-left corner and two copper layers. Top is the component side. J1 is on the left edge region, J2 and J3 on the right edge region, U1 near the left-center, and U2 near J3. All components remain on the top side. The exact placement, track vertices, vias, and library graphic bytes are committed as golden native fixtures with the first format implementation; the passing route must connect every net and satisfy [rules.md](rules.md). This permits a human to complete placement and routing through the normal Altium-like UI rather than copying a prescribed route.

Fixture geometry is defined in millimeters before conversion to native 1/10000-mil units. Headers have 2.54 mm pin pitch, 1.8 mm diameter circular copper pads and 1.0 mm plated drills. `TO220_3_THT` has three 1.8 mm diameter copper pads at x offsets −2.54, 0, +2.54 mm with 1.0 mm plated drills. The other package pad numbers and outlines are stored in the footprint library golden fixture; the first format implementation must publish a readable geometry export beside it. `TP_1P0_SMD` is a 1.0 mm circular top-copper pad. These values support software checks only. All copper stays at least 0.25 mm from the board edge. Default signal track width is 0.25 mm; `VIN12`, `VIN_FUSED`, and `+5V` use 0.50 mm. Different-net copper clearance is 0.20 mm, and drill-to-unrelated-copper clearance is 0.25 mm. The output job is the profile in [outputs.md](outputs.md).

## Acceptance journeys and mutations

1. Capture the schematic, bind every footprint, run ERC, and compare the compiled net graph with the table. A wrong pad mapping or missing footprint produces the named finding and blocks only its ECO row.
2. Apply Update PCB, place and manually route the board, run DRC, save each document, reopen, and verify persistent IDs, pad membership, position, routes, and a clean check result. Produce and independently parse the Gerber and drill set.
3. Change R1's designator and rerun Update PCB; preserve its PCB identity, location, and routes. Change a net label without changing pin membership; propose a net rename rather than recreation.
4. Introduce the seeded ERC/DRC faults from [rules.md](rules.md); verify rule IDs, affected objects, and clearing after repair.
5. Make an MCP edit in the visible session and verify its GUI appearance and undo; make a stale concurrent edit and verify no state change. Repeat a saved edit in background mode, then open visibly.

The exact golden object IDs, positions, route vertices, and output hashes are implementation artifacts, reviewed alongside the native-format fixture. They must not be substituted for this netlist or the datasheet pin maps.

**Fixture status, 2026-11-29:** The original [`fixtures/power_io`](../../fixtures/power_io) remains empty on the PCB side for the ECO journey. The separate [`fixtures/power_io_routed`](../../fixtures/power_io_routed) provides the fully placed and connected golden native board. Both have the revised orthogonal schematic. The routed fixture's readable `footprint_geometry.json` and `board_layout.json` expose pad geometry, placements, net membership, track vertices, and vias in millimeters. Its tracks use horizontal, vertical, and 45-degree segments. `SHA256SUMS` pins those exports and native files. The reopened board has zero ERC and DRC findings, and its no-edit PCB save preserves the golden bytes. The included output manifest reports `passed`; an independent Gerber/Excellon parser read six Gerbers and 19 plated holes, and all file hashes matched. [Desktop evidence](../verification/desktop-routed-2026-11-29.md) verifies opening, layer inspection, DRC, Save All/reopen, and Output Job generation on a disposable copy. A human placing and manually routing all 17 parts from the empty fixture, physical footprint review, and fabrication signoff remain separate acceptance work.
