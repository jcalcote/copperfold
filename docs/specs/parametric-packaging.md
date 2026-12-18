# Parametric component packaging

0.6.0 work in progress · P1 and P1B implemented 2026-12-17. See [additional families](#additional-package-families--p1b--2026-12-17).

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

## Additional package families · P1B · 2026-12-17

[Altium's footprint documentation](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint), reviewed 2026-12-17, describes choosing a pattern and then completing pattern-specific pages. Copperfold uses the existing **Components → Generic Components** form with inline dimension controls and a top view. **Footprint Wizard** remains the raw geometry path. For these families select **Package from dimensions…** instead. Example buttons replace the current draft. Inspect the dimensions even when starting from a named stock package. The examples illustrate a mounting style and are independent of the selected stock size.

| Search | Editable measurements and conventions |
| --- | --- |
| Resistor or diode | Horizontal axial body length, diameter, standoff, formed pitch and round lead. Allow one lead diameter on each side for bending. Diode pad 1 is K. |
| Film capacitor | Independent X, Y, Z, standoff, lead diameter and pitch. |
| Resistor or capacitor | Chip body, termination length, independent copper land length, width and center span. The example starts at 0603. |
| Screw terminal block | 2–64 poles, pitch, rectangular pin section, body and distance from row to front edge (negative Y). Adjust body length when changing count. |
| 555 or compatible IC | DIP or SOIC as available for the symbol. Number down the left edge then up the right in top view. Span is the distance between terminal row centers. DIP uses flat leads. SOIC accepts separate contact and land dimensions. |
| Generic QFN IC | Stock QFN16 has no exposed pad. Physical examples have 16 or 32 perimeter contacts plus one numbered exposed pad. Square bodies support 2–32 contacts per side. Number down the left, then across the bottom, up the right and across the top. The EP follows the perimeter pins. Verify the EP connection against the device drawing. |

Use mm or mil and retain the source of each measurement. **Compare electrical ratings and board fit** identifies rating changes, movement of pad centers, mounting changes, and incompatible pin counts. Through-hole checks use the maximum lead diameter or rectangular diagonal and screen cumulative pitch tolerances. The fit check uses the body envelope. It does not model individual bends, component lead clearances or enclosure details. A change to pin count requires component replacement. Click **Place** then the sheet, or **Apply** for edits. Esc discards a draft. Use the normal ECO to transfer changes.

In MCP select a compatible entry in `physical_presets` returned by `eda.generic_search` and pass it as `spec.physical`. For pattern housings edit `housing.dimensions` in µm. Keep all required keys. Count only perimeter pins in `housing.pins`. For surface mounting give the land center span, length along the contact and width across it. QFN requires an even span in µm and a square exposed land. Its full paste flash is disabled and replaced by two rows of two openings with 0.2 mm webs and margins. Check stencil requirements separately. These are editable engineering examples with explicit land dimensions. No IPC calculation, supplier match, automatic datasheet extraction or detailed STEP generation is implied.
