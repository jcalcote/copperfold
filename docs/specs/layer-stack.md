# Multilayer boards

Implemented subset for 0.5.0. See [ADR 0045](../adr/0045-layer-stack.md) and [desktop evidence](workflow-matrix.md#w08-24).

## Stackup

With the PCB active, choose **Design → Layer Stack Manager**. Choose a preset or add a layer above Bottom. Edit the foil name, copper thickness and the dielectric immediately below it. Thicknesses are in µm. Enter the material name and relative permittivity separately. The name does not perform a material lookup. The manager shows total thickness in mm. An explicit stack determines 3D board thickness. Without one, existing mechanical settings still apply.

Use Up and Down to reorder inner rows. Their dielectric settings travel with them. Top and Bottom stay outside. Presets replace the draft including plane and via definitions. Cancel or Escape discards it. Apply validates the complete stack and reports errors in the status area. Reopen a stale draft after an intervening edit. Use **Save All** to save both the PCB and output job. Verify the plot list after loading individual historical documents.

Choose a board net in Signal / plane to dedicate an inner layer. The generated plane follows the board perimeter and respects clearances, cutouts and keepouts. To split it, place an ordinary higher priority polygon for another net. Follow normal dead copper rules. Disable dead copper removal on a deliberately isolated split if needed. A plane cannot carry signal tracks. A positive plot shows the resulting copper.

## Routing and pad stacks

Use the layer tabs, Ctrl+L or keypad star. Single-layer display, visibility, layer sets and route pickup use the board stack. Switch layers at a waypoint to route through a via. A matching entry on **Via Types** selects that span in either direction. Otherwise the router creates a through via. A coincident via covering both foils can be reused. A plated through pad connects all foils. Crossing traces on separate foils remain separate.

On Via Types, choose the upper start foil and the lower end foil. Select Microvia only for adjacent foils. A definition applies to all vias on that span, including their drill program. Select individual foils to override the round land diameter in µm. Other foils use the via size. Manual via placement can choose a defined span. A free round Multi-Layer pad with equal width and height has per-foil overrides under Pad stack. Each diameter must exceed the drill. Each plated stack has a common annulus, optional wider lands and one drill.

## Data and outputs

The engine command SetStack and MCP tool eda.pcb_set_stack replace the ordered rows atomically at the expected revision. Read board.stack from the PCB document. An absent stack means legacy Top and Bottom. Each row has layer, name, copper_um, dielectric_um, material and dk_milli (4200 means 4.2). Bottom has zero dielectric. Optional plane is a board net UUID. An optional via_types array on a start row contains end, micro and lands_um pairs such as [["inner_1",650]]. Layer keys are top_copper, inner_1 through inner_62 and bottom_copper. A primitive uses face {"inner":1} for one inner foil, span ["top_copper","inner_1"] for a partial via or lands_um for a round through pad.

New layers join an output job with enabled copper plots. Removed plots drop out. Intentional subsets remain possible. Check every required layer before manufacturing. Stable file names such as inner_2_copper.gbr follow identity. Read stackup.csv for physical order. Plated through and nonplated programs retain their names. Partial and micro drills use physical numbering from L1 at the top, for example plated-L2-L3.drl or micro-L1-L2.drl. Review stack and process limits with the fabricator. Internal planes are positive Gerbers.

## Electrical estimates and limits

The Impedance tab uses the entered trace width and length and each signal row's copper, spacing and Dk. It estimates single-ended impedance, ps/mm and total propagation time. It assumes a continuous adjacent reference for outer microstrip or a homogeneous symmetric stripline between two reference planes. It tolerates 1 µm rounding between adjacent gaps. It does not check reference continuity. Asymmetric inner cases and invalid estimates are skipped. No differential field solve, frequency dependence, mask correction, impedance-driven width rule or delay enforcement is implied.

The manager is a window with three tabs. Document docking, material libraries, rigid-flex substacks, backdrills, drill aspect constraints, multiple via technologies per span, complete component-pad stacks, negative plane editing, plane-specific split inspection and stacked HDI process validation remain open. Push automation only moves eligible through vias. Mechanical preview includes the foil depths and surface drill openings. Detailed partial bore walls and blind cavities in STEP remain open. Buried-via IPC test access is unsupported. Inner artwork, advanced query scopes and full verification of high layer counts remain open.

## Public references

Reviewed 2026-12-16. [Altium layer stack](https://www.altium.com/documentation/altium-designer/pcb/defining-layer-stack) covers the Design entry and manager tabs. [Pads and vias](https://www.altium.com/documentation/altium-designer/pcb/pads-vias) and [interactive routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) inform layer switching, spans and land overrides. [Internal and split planes](https://www.altium.com/documentation/altium-designer/pcb/internal-power-split-planes) describes the target plane workflow. The estimates use [Analog Devices MT-094](https://www.analog.com/media/en/training-seminars/tutorials/mt-094.pdf). No licensed Altium session or output was used.
