# Parametric component packaging

0.6.0 work in progress · P1 and P1B implemented 2026-12-17. [P2 surface land sizing](#calculated-surface-lands--p2) implemented 2026-12-18. See [additional families](#additional-package-families--p1b--2026-12-17). [P3 generated bodies](#generated-package-bodies--p3) implemented 2026-12-18. [P4 footprint batches](#footprints-batch-generator--p4) implemented 2026-12-18.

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

In MCP select a compatible entry in `physical_presets` returned by `eda.generic_search` and pass it as `spec.physical`. For pattern housings edit `housing.dimensions` in µm. Keep all required keys. Count only perimeter pins in `housing.pins`. For surface mounting give the land center span, length along the contact and width across it. QFN requires an even span in µm and a square exposed land. Its full paste flash is disabled and replaced by two rows of two openings with 0.2 mm webs and margins. Check stencil requirements separately. These are editable engineering examples with explicit land dimensions. The P1B manual presets do not calculate IPC lands, match suppliers, extract datasheets or generate detailed STEP geometry.

## Calculated surface lands · P2

Implemented 2026-12-18. The [Altium IPC wizard](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint) targets IPC-7351B, accepts component limits and displays land and fillet information. Copperfold uses an inline **Generic Component** editor in place of the PCB library wizard. The public [SnapEDA SOIC equations](https://blog.snapeda.com/2015/07/13/the-ipc-7351-specification-explained-soic-components/), [gull-wing goals](https://www.cskl.de/fileadmin/csk/dokumente/produkte/pcbl/The_PCB_Footprint_Expert_Solution_Presentation_by_CSK_and_PCB_Libraries.pdf#page=59) and [LibrePCB chip examples](https://github.com/LibrePCB/librepcb-parts-generator/blob/master/generate_chip.py) informed the estimates. All consulted 2026-12-18. The scope, full-range tolerance convention, geometry guards, names and rounding below are Copperfold decisions. No licensed IPC text or Altium output was used. **Conformance to IPC-7351B is unverified.** Check the actual part drawing, process capabilities and manufacturer land recommendations.

### Operation

1. Open **Components**, select a generic resistor, capacitor or compatible SOIC device such as the 555. Choose **Package from dimensions…**. Click **Chip 0603 · calculated** or **SOIC-8 · calculated** for illustrative, unconfirmed limits. This replaces the draft. To retain existing chip or SOIC measurements select **Calculate lands from tolerances** instead.
2. Enter minimum, nominal and maximum measurements. For a chip enter body X, body Y and contact length. For SOIC enter lead width, contact length and opposing tip-to-tip span. Existing SOIC recipes use contact center span as labeled. Supply nominal pitch. Set fabrication and placement tolerances directly, each 0–1 mm. Defaults are 0.10 mm each. Unspecified limits block calculation. Equal limits explicitly select zero variation.
3. Choose **A · Most**, **B · Nominal** or **C · Least**. Review fillets, outer span, inner gap, land length and width, center spacing, courtyard excess and top view. **Override dimensions…** freezes applied center spacing, length, width and courtyard excess. A yellow warning, footprint name and Properties distinguish overrides. **Restore calculated dimensions** resumes automatic sizing. Unchecking calculation restores manual mode and clears the policy.
4. Use the normal comparison, placement or Apply, save and ECO workflow. Esc discards edits. The interactive Atlas shows the six native example patterns. MCP clients copy a non-null `calculation_example` from `eda.generic_search` into `spec.physical`. Set `calculation.density` to `most`, `nominal` or `least`. Inspect `eda.generic_preview` → `review.sizing` before `eda.schematic_put_generic`. To override, copy `calculated` into `calculation.override_size`, edit its fields and inspect `applied`. Clear the override with null.

### Calculation contract

Units are µm. For a chip with nominal length ≥1600, L is body length, W is body depth and T is termination length. For SOIC with pitch ≥800, L is tip-to-tip span and W is lead width. Compute inner spacing S from the interval L − 2T. If center span D is supplied instead, derive L = D + T and S = D − T directly. For example Smin = Dmin − Tmax. Reject nonpositive minimum gaps. Other families use their existing manual or drilled land workflows.

Let R(V) = √((Vmax − Vmin)² + F² + P²), where F and P are fabrication and placement inputs. Compute Z = Lmin + 2 toe + R(L), G = Smax − 2 heel − R(S), X = Wmin + 2 side + R(W). Round Z up and G down to even µm, X up to whole µm. Land length = (Z − G)/2, center span = (Z + G)/2, width = X. Expand the union of body and lands by the courtyard excess on every side. Normal land overlap, contact overlap and artwork checks still apply.

| Geometry | A toe / heel / side / excess | B | C |
| --- | --- | --- | --- |
| Chip | 550 / 0 / 50 / 500 | 350 / 0 / 0 / 250 | 150 / 0 / −50 / 120 |
| SOIC | 550 / 450 / 50 / 500 | 350 / 350 / 30 / 250 | 150 / 250 / 10 / 100 |

### Independent worked examples

Calculated separately with floating-point square roots and final rounding. The Rust implementation uses integer square roots. Both examples use F = P = 100. Chip limits are L 1500–1700, W 750–850, T 250–350. SOIC-8 uses L 5800–6200, W 370–450, T 500–700, pitch 1270 and body depth 5080. For nominal chip density, Z = 1500 + 700 + √60000 rounded up to 2446. G = 1200 − √180000 rounded down to 774.

| Example | Z / G | Land length × width | Centers | Courtyard X × Y |
| --- | --- | --- | --- | --- |
| Chip A | 2846 / 774 | 1036 × 1024 | 1810 | 3846 × 2024 |
| Chip B | 2446 / 774 | 836 × 924 | 1610 | 2946 × 1424 |
| Chip C | 2046 / 774 | 636 × 824 | 1410 | 2286 × 1090 |
| SOIC A | 7326 / 3486 | 1920 × 633 | 5406 | 8326 × 6080 |
| SOIC B | 6926 / 3686 | 1620 × 593 | 5306 | 7426 × 5580 |
| SOIC C | 6526 / 3886 | 1320 × 553 | 5206 | 6726 × 5280 |

## Generated package bodies · P3

2026-12-18 · [Altium footprint creation](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint) describes optional 3D/STEP generation, 2D and 3D preview, embedded models and external STEP. [3D bodies](https://www.altium.com/documentation/altium-designer/pcb/3d-bodies) describes placement and standoff. Copperfold embeds the dimensional recipe in the generic footprint and offers explicit export in the same form. For multiple parts see [P4](#footprints-batch-generator--p4).

1. In Components choose a generic part and its package from dimensions. Enable **Produce 3D / STEP model**. For through-hole parts enter the lead length below the mounting face, including board thickness (default 3 mm, range 0.01–100 mm). Surface contacts use zero. Standoff controls the case above that face independently.
2. Compare **2D** lands with **3D**. Drag to rotate or reset with Top, Front or ISO. Gold crosses locate pad centers and the ring identifies pad 1. Check the lead span and height against the drawing. Correct invalid dimensions or turn generation off to continue with the envelope alone.
3. **Save STEP…** writes the standalone part in footprint coordinates. Placement and edits follow the existing generic review and PCB ECO. Generation changes the footprint revision without changing pads, drills or pin mapping. A linked model overrides the generated board model. Removing it restores generation. A custom copy retains standalone STEP geometry.

Use the upper case envelope when available. Radial cans have round legs, axial resistors and diodes have horizontal cylinders with formed leads, and film packages and terminal blocks have rectangular housings. Chip contacts wrap the ends. DIP has flat leads, SOIC has gull wings and QFN includes the exposed pad when specified. These are clearance approximations. Bends are mitred, some contact thicknesses are estimated and case details such as screws and markings are omitted. Verify the manufacturer's drawing before relying on fit.

For MCP set `spec.physical.body` to `{"below_face_um":3000}` for through-hole or `{"below_face_um":0}` for surface mount. `eda.generic_preview` returns `generated_model` with bounds in mm, solid count and optional STEP text requested with `include_step:true`. Requesting STEP without generation fails. Use the same spec with `eda.schematic_put_generic` to place or edit.

## Footprints Batch Generator · P4

2026-12-18 · [Altium PCB Libraries](https://www.altium.com/documentation/altium-designer/components-libraries/file-based-libraries/pcb) describes Tools → IPC Compliant Footprints Batch Generator, one package type per input, multiple files and density levels, and current or separate library destinations. Copperfold uses **Tools → Footprints Batch Generator** in an open project. It targets the project's footprint library and uses its own CSV templates. Export spreadsheets as CSV. Native Excel, Altium template compatibility and separate library output remain open. [W03](retro-w03-batches.md) covers local intake, review and recovery. The P2 limits on IPC claims apply.

1. Choose **Add template** to start from sample dimensions or **Add Files…** to read UTF-8 CSV tables. On X11 drop CSV files over the input list. On native Wayland use **Add Files…** or paste into a template. Hover to check a path before removing a same-named file. Failed file intake adds none of the requested files. **Save CSV…** exports the selected draft to a new, unused .csv path. The Atlas also offers the same templates. Check measurements against the drawing. Edit fields, duplicate or delete rows, or use **Edit raw CSV** for pasting tables. Remove takes the selected table out of the batch and leaves its source file intact.
2. Keep every header once. Column order is free. The header counts as record 1. Keep one `package_v1` key per file. Supported keys are radial, axial, diode, film, terminal, chip, dip, soic, qfn, chip_calc and soic_calc. Use unique designations or revisions for different parts. Check the designation when changing pin count. Existing schematic symbol compatibility still depends on the number of pins.
3. Dimensions are unsigned integer µm. Blank optional limits stay unknown. Use true or false for polarity. Use `source.document`, revision, drawing, method and page for shared drawing references. Source confirmation stays off. Per-measurement overrides and manual overrides of calculated sizes remain single-package operations. A blank `below_face_um` leaves the envelope alone. Use 0 for a generated surface model or a through-hole tail length including board thickness. For calculated templates select `all`, `most`, `nominal` or `least` under `calculation.density`.
4. **Preview** lists creation, reuse, linked STEP overrides or errors per output. Select a result to revisit its input row. Repair invalid rows, conflicting names or local geometry changes before generating. Editing data or changing the project revision invalidates the review. Limits are 2 MB combined input and 256 outputs including density expansion and repeated entries.
5. Cancel before **Generate** to abandon the batch. Generation adds the new definitions as one bounded undoable change. There is no mid-operation Stop. Cancel or Escape discards the draft. Save All persists the library. Reuse a compatible recipe from **Configure Generic → Package from dimensions → Project variants**. No schematic instance, board change, ECO or purchase is implied by generating a library.

MCP exposes `eda.footprint_batch_preview` with no arguments for templates. Pass `tables` as an array of CSV strings for a read-only report. `created` counts prospective new footprints. Submit the same tables with `expected_revision` to `eda.footprint_batch_generate`. All-existing batches have nothing to commit. See [ADR 0066](../adr/0066-footprint-batches.md).

## Reviewed physical variants · 2026-12-22

[W01 contract and dated public references](retro-w01-physical.md). Read the generated package name when placing and in Project Components. A stock preset can have a different pitch. Changed value or dimensions require another review. Compare again after editing. If recalculation would change a stored definition, opening the editor preserves the saved part and withholds approval for the new preview. Reversing a reviewed radial in MCP requires clearing review on the original orientation, then confirming the revised mapping at the new revision. Check the ECO separately.

Check stated limits for terminal collisions. Check exposed lands against perimeter contacts and perimeter lands against exposed contacts as well as checking copper spacing. A valid nominal preview cannot justify an overlapping specified extreme. If an orientation indicator cannot clear copper, correct the dimensions before applying. Existing approved artwork is retained on disk.
