# Parametric component packaging

0.6.0 work in progress · P1 implemented 2026-12-17 for vertical radial electrolytic capacitors.

## From schematic to purchasing

Allow electrical capture before choosing a manufacturer. A generic capacitor carries capacitance, rated voltage, tolerance, temperature, polarity and mounting requirements. A mechanically specified variant adds a reviewed physical envelope and land pattern. A selected manufacturer part adds the exact manufacturer, part number and dimension source. Track missing data and review separately. A supplier match alone cannot establish fit. Surface incomplete reviews before fabrication or purchasing.

Use **Components → Generic Components → Polarized electrolytic capacitor → Radial package from dimensions…** and **Properties → Configure Generic**. The existing Footprint Wizard remains the separate raw array editor. Offer compatible variants on one schematic symbol. Preserve component and pin identities. Show the proposed changes before applying an ECO. Never overwrite another instance's shared definition. Keep the recipe, geometry and source information in the project. Existing designs reopen unchanged.

## Radial capacitor workflow

- Enter body diameter, mounted height above the board, lead spacing and lead diameter independently. Distinguish maximum housing dimensions from nominal values. Existing 2D body height describes the second in-plane dimension.
- Review finished hole, land diameter, courtyard clearance, polarity and orientation. Preview a descriptive variant name including diameter, height and pitch. Preserve distinct recipes even where names or copper coincide.
- Generate pads, drills, polarity marking, clipped silk, assembly outline, courtyard and optional cylindrical 3D body. Use the envelope for clearance and height checks without requiring STEP. Identify unknown dimensions and unverified limits.
- Compare substitutes against the actual board. Recheck neighbors for diameter changes, enclosure limits for height and finished holes for lead changes. Flag changed pitch for footprint replacement and reversed polarity for explicit pin review. Check electrical ratings independently. Retain the previous assignment on cancellation. Keep different orderable parts distinguishable in the BOM.

## Acceptance

Use a disposable 470 µF, 25 V fixture. At 5 mm pitch compare 10 × 12.5, 10 × 20 and 12.5 × 12.5 mm cans (diameter × mounted height). Put a neighbor where only the wider can conflicts and set a 16 mm height limit. Verify independent findings, unchanged copper for body-only edits, and isolation of a second instance. Test an oversized lead, a 7.5 mm pitch and reversed polarity. Exercise cancellation, undo, ECO, save/reopen, BOM and independent drill and silk inspection.

Verify desktop and MCP against the same Rust generator. Update the interactive Atlas and record design and interaction evidence in the workflow matrix. Extend the approach later to axial parts, film capacitors, LEDs, magnetics, terminal blocks, heatsinks and relays.

Public Altium references reviewed 2026-12-17 cover [footprint selection and ECO](https://www.altium.com/documentation/altium-designer/schematic/placed-components), [3D bodies](https://www.altium.com/documentation/altium-designer/pcb/3d-bodies) and [placement rules](https://www.altium.com/documentation/altium-designer/pcb-placement-rules). The staged review and capacitor form are Copperfold proposals. Build on the [existing wizard](generic-library.md#footprint-wizard) and [mechanical checks](mechanical.md).


## P1 workflow and limits

Search **electro** in Components. Enter the desired value, choose **Radial package from dimensions…**, and select a starting example. The three chips load complete illustrative recipes in millimetres. **Project variants** reuses saved physical packages. **Use standard package** returns to the catalog selector. Presets replace the draft. Cancel or Escape discards it. Use **Voltage mV** for the electrical requirement, e.g. 25000 for 25 V.

The dimension grid accepts mm or mil and stores nearest integer µm. A cleared cell is unknown. Standoff can be explicitly zero. Enter minimum and maximum for asymmetric bounds. The case and terminal diameters, height and standoff use maximum where provided and nominal otherwise. Pitch requires a nominal value. A minimum alone can be recorded but cannot define a usable envelope. These are screening bounds. The drawing must distinguish housing height from total mounted height.

**Calculated** adds the diametral allowance to lead diameter and twice the radial ring to that finished hole. The editable defaults of 0.30 and 0.40 mm are examples. **Manufacturer** requires a document reference and explicit finished hole and land values. **Custom** accepts independently chosen values. All modes check obvious hole, land, polarity and spacing errors. Circular and square lands are centered about the origin. Positive pad 1 is square and on the left in top view unless reversed. The assembly circle, courtyard, clipped polarity silk and cylindrical mechanical envelope derive from the same recipe. The existing mechanical viewer uses the envelope without requiring STEP. Detailed solids, lead forming, process capability and IPC calculations remain follow-up work.

Use **Package source and verification** for shared metadata or **Shared → Override source** on a dimension. The reference is descriptive metadata and does not import a file. Record the document, revision, page, drawing, method and confirmation. Source confirmation and component review are separate. The generator does not automatically extract or verify a datasheet.

**Compare electrical ratings and board fit** checks the current draft against the placed instance, using its PCB position if available. It reports missing limits, electrical changes, fit risks and ECO consequences separately. Check height and body spacing in PCB Checks. The proposal leaves the project untouched. A reversed orientation requires explicit pin review when switching physical recipes. Applying registers a project variant. Transfer through the usual ECO. If saved geometry differs from the generated variant, use a new revision and inspect all changes. A custom copy is independent of the recipe.

## MCP

1. Call `eda.generic_search` with query `electro`. Choose family `electro` and copy one of the three `physical_presets` into `spec.physical`. Leave `spec.arrays` empty. The catalog package field is a fallback for standard mode.
2. Set `spec.value` and `spec.ratings.voltage_mv`. Edit `physical.housing` measurements as `min_um`, `nominal_um` and `max_um` with optional per-field source. Each recipe carries a generator revision and an independent drawing revision.
3. Call `eda.generic_preview` with the spec and optionally a placed `component_id`. Inspect `review`, `footprint.details.physical`, the symbol and pad mapping. Preview does not mutate the session.
4. Call `eda.schematic_put_generic` with the current revision, spec and place or edit target. Reopen with the normal project API. Recipes are project-owned. See [ADR 0063](../adr/0063-physical-package-recipes.md).

The Atlas comparison uses the three generated land patterns and a simplified side view. It lets the reader vary neighbor distance and height limit. It is an illustration, independent of the project's PCB rules.
