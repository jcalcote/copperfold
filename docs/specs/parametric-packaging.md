# Parametric component packaging

Planned for 0.6.0 · 2026-12-17 · First family: vertical radial electrolytic capacitors.

## From schematic to purchasing

Allow electrical capture before choosing a manufacturer. A generic capacitor carries capacitance, rated voltage, tolerance, temperature, polarity and mounting requirements. A mechanically specified variant adds a reviewed physical envelope and land pattern. A selected manufacturer part adds the exact manufacturer, part number and dimension source. Track missing data and review separately. A supplier match alone cannot establish fit. Surface incomplete reviews before fabrication or purchasing.

Use **Components → Generic Components → Footprint Wizard** and **Properties → Configure Generic**. Offer compatible variants on one schematic symbol. Preserve component and pin identities. Show the proposed changes before applying an ECO. Never overwrite another instance's shared definition. Keep the recipe, geometry and source information in the project. Existing designs reopen unchanged.

## Radial capacitor workflow

- Enter body diameter, mounted height above the board, lead spacing and lead diameter independently. Distinguish maximum housing dimensions from nominal values. Existing 2D body height describes the second in-plane dimension.
- Review finished hole, land diameter, courtyard clearance, polarity and orientation. Preview a descriptive variant name including diameter, height and pitch. Preserve distinct recipes even where names or copper coincide.
- Generate pads, drills, polarity marking, clipped silk, assembly outline, courtyard and optional cylindrical 3D body. Use the envelope for clearance and height checks without requiring STEP. Identify unknown dimensions and unverified limits.
- Compare substitutes against the actual board. Recheck neighbors for diameter changes, enclosure limits for height and finished holes for lead changes. Flag changed pitch for footprint replacement and reversed polarity for explicit pin review. Check electrical ratings independently. Retain the previous assignment on cancellation. Keep different orderable parts distinguishable in the BOM.

## Acceptance

Use a disposable 470 µF, 25 V fixture. At 5 mm pitch compare 10 × 12.5, 10 × 20 and 12.5 × 12.5 mm cans (diameter × mounted height). Put a neighbor where only the wider can conflicts and set a 16 mm height limit. Verify independent findings, unchanged copper for body-only edits, and isolation of a second instance. Test an oversized lead, a 7.5 mm pitch and reversed polarity. Exercise cancellation, undo, ECO, save/reopen, BOM and independent drill and silk inspection.

Verify desktop and MCP against the same Rust generator. Update the interactive Atlas and record design and interaction evidence in the workflow matrix. Extend the approach later to axial parts, film capacitors, LEDs, magnetics, terminal blocks, heatsinks and relays.

Public Altium references reviewed 2026-12-17 cover [footprint selection and ECO](https://www.altium.com/documentation/altium-designer/schematic/placed-components), [3D bodies](https://www.altium.com/documentation/altium-designer/pcb/3d-bodies) and [placement rules](https://www.altium.com/documentation/altium-designer/pcb-placement-rules). The staged review and capacitor form are Copperfold proposals. Build on the [existing wizard](generic-library.md#footprint-wizard) and [mechanical checks](mechanical.md).
