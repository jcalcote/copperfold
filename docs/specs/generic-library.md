# Offline generic components

0.4.0 design, 2026-12-16

A blank project must support offline capture through manufacturing without a supplier login. Families describe electrical behavior, numbered pins, symbol art, compatible land patterns, example values and simulation capabilities. A family is a functional topology or construction with different selection criteria, not one row per preferred value or package.

## User contract

1. Open Components on a schematic. Browse Generic Components by family or search by name, common alias, package and passive value. A tile opens the configuration. The user can change the value, package and applicable ratings and inspect the symbol, numbered pads and dimensions before placement. Keep the local library and manufacturer search accessible.
2. Place, rotate, repeat or cancel with the existing component tool. A project owns its used definitions. Two variants share geometry and store independent parameters. A placeholder is red and reported during validation. Explicitly reviewing the parameters and pin map releases the placeholder even without a manufacturer. A review is a designer decision and cannot certify manufacturing compatibility.
3. Reopen the configuration from Properties. A compatible change retains instance and pin identities. Do not silently replace a footprint on copper. Review the resulting ECO. A part can also be copied into the component editor for independent work.
4. Attach manufacturer and ordering identity only on explicit selection. Match fixed resistors with the existing supplier adapters. Other families can record a manually verified manufacturer reference. Changing the electrical definition invalidates a previous selection. BOM lines distinguish differing ratings and order identities.
5. Simulate supported primitives using the design value. Keep approximations visible and require review of model mappings. Show missing model coverage explicitly.

## Verification

Generate and validate each family/package combination. Exercise a timer, regulator, relay driver, amplifier and digital logic circuit on disposable copies, including compiler, ERC, ECO, save/reopen, BOM and output checks. Distinguish valid land pattern data from tested assembly. Exercise schematic placement, reconfiguration, cancel, undo and search in the desktop. Record the tested extent and open differences in the workflow matrix.

## Reference boundary

Public sources reviewed 2026-12-16. [Altium generic templates](https://www.altium.com/documentation/altium-designer/components-libraries/generic-components) describe a Workspace template plus a symbol and a list of icon keys. These keys are not an inventory of supplied parts. [Components panel](https://www.altium.com/documentation/altium-designer/schematic/searching-placing-components) describes generic tiles, red outlines, ERC and replacement. Copperfold intentionally ships local definitions and accepts reviewed manufacturer-independent parts. Exact local ratings, review gesture and placement defaults are engineering choices.

[IEC 60063](https://webstore.iec.ch/en/publication/22011) provides the preferred-number context. [IEEE 315](https://standards.ieee.org/ieee/315/515/) and [IEC 60617](https://webstore.iec.ch/en/iec_catalog/product/preview/?id=L3B1Yi9wZGYvcHJldmlldy9pbmZvX2llYzYwNjE3e2VkMS4wfWIucGRm) are convention references. Use original linework. No standard database or vendor library is redistributed. [IPC-7351 overview](https://www.ipc.org/TOC/IPC-7351.pdf) and [Vishay land examples](https://www.vishay.com/docs/52032/chpht.pdf) illustrate package-dependent mounting assumptions. These are nominal Copperfold patterns without IPC certification. Verify dimensions, lead order, drill and body clearances against the selected device before manufacture.

Pin and package references include TI [555](https://www.ti.com/lit/ds/symlink/ne555.pdf), [LM358](https://www.ti.com/lit/ds/symlink/lm358.pdf), [LM340](https://www.ti.com/lit/ds/symlink/lm340.pdf), [HC00](https://www.ti.com/lit/ds/symlink/sn74hc00.pdf) and [LVC1G02](https://www.ti.com/lit/ds/symlink/sn74lvc1g02.pdf). [ngspice manual](https://ngspice.sourceforge.io/docs/ngspice-39-manual.pdf) is the device and netlist reference. No external model files are bundled.

## Implemented inventory

The [registry](../../crates/eda-engine/src/generic/catalog.rs) defines 98 families, 62 shared patterns and 216 supported combinations. The original 0.4.0 release had 97 families, 61 patterns and 213 combinations. The added QFN family uses QFN16. [M8N2](013-m08n2.md) adds Radial5 and Radial7.5 to the Jumper family alongside its Row2 default. All three patterns already serve other families. The count includes different lead orders, breakout interfaces and single-package representations of multi-gate ICs. It excludes value permutations. These are original templates. They do not establish the contents of an Altium installation.

| Group | Families | Examples |
| --- | ---: | --- |
| Passives | 20 | Fixed and variable resistors, capacitors, magnetics, oscillators |
| Diodes and protection | 17 | Signal and power diodes, LEDs, fuses |
| Transistors and isolation | 15 | BJT, MOSFET, JFET, optocouplers |
| Analog and power | 14 | 555, amplifiers, regulators, source terminals |
| Logic | 12 | Single gates, quad NAND, dual flip-flop |
| Switches and relays | 8 | Push button, changeover, relay modules |
| Connectors and audio | 12 | Headers, terminal blocks, breakouts, transducers |

Open **Components → Generic Components**. Click a family tile to configure a variant. Use its separate **Place** control to start placing the displayed configuration directly. Examples include `20k tht`, `4k7 0603`, `100nF`, `555` and `bjt`. A package code takes precedence over a bare number. Use `1206Ω` for that resistance. Enter in the shared search field still opens Manufacturer Part Search. Generic browsing is local.

Use **Place**, move to the sheet, rotate with Space, click to place, repeat and finish with Esc. Select the placed instance and choose **Properties → Configure Generic**. Numbered pad mappings remain fixed. Changing a header contact count requires a new component. A custom copy starts an independent single-unit definition in the component editor. Its pad and symbol IDs are new. Placed instances keep their original definitions.

Use **Match resistor** for fixed resistors. Select an offer and **Use this order code and review**. Resistance, surface package code or axial mounting, maximum tolerance and minimum power are checked against the request. Verify actual pitch, voltage, temperature coefficient and other requirements manually. Only the ordering identity is copied. Numeric fields retain design requirements. After requirements change, use Match resistor again or re-enter the ordering details. MCP edits that explicitly reselect the same order must set `target.reselected_order` to true. Other families accept manual ordering details. Zero numeric ratings are unspecified. BOM columns use ppm, mW, mV, mA and ppm/K. Different value spellings can produce separate lines.

Simulation uses reviewed assignments. R, C and L use the passive parser. Illustrative models include the timer, simple transistor and logic families, relay, op amp and fixed regulator. Changing display text does not refit a model. For example, the regulator models a 5 V output with 2 V dropout. The illustrative amplifier has a fixed swing relative to its negative rail. Source terminals require a separate dashboard stimulus. Other families may require an external model. No model or design review establishes supplier qualification.

## Review and revision

[U06 review](retro-u06-generics.md) · 2026-12-22. Red outlines indicate pending review. Validate Project reports ERC_GENERIC_COMPONENT as Error by default. Double-click the finding to locate its instance. Check the intended device and pin assignment even when the order code came from a search. A reviewed design need not have an order code. An exported diagnostic BOM can still contain Placeholder rows. Do not treat the existence of that file as approval for manufacture.

Change the requirements first, then review the resulting configuration. When a proposed footprint update would detach copper, the ECO row remains pending. Revise the package or resolve the routing before trying again.

## Shared operations

See [U06](retro-u06-generics.md) for the editing and review contract.

`eda.generic_search` accepts a string `query`. An empty query lists all families. Each row includes its default or inferred `spec`, package choices, prefix and ordered pins. A star denotes contact numbers determined by the selected row size.

`eda.schematic_put_generic` takes `expected_revision`, a complete `spec` and a `target`. The shared engine uses one transaction for library materialization, optional wire insertion and placement. A failed command preserves the previous revision. To edit, supply `{"action":"edit","component_id":"…"}` as the target. The following example omits the session revision.

```json
{
  "spec":{"family":"r","value":"20k","package":"0603","ratings":{"tolerance_ppm":10000,"power_mw":100}},
  "target":{"action":"place","sheet_id":"…","designator":"R1","position":{"x":"50","y":"40","unit":"millimeter"}}
}
```

See [ADR 0032](../adr/0032-generic-components.md) and [acceptance evidence](workflow-matrix.md#offline-generic-components--2026-12-16).

## Display modes

**Preferences → Schematic → Graphical Editing → Generic symbol mode** sets a user default across schematics. New profiles start with ANSI. Existing profiles inherit the previous resistor setting. Choose **Mode** in the generic configuration or on a placed component in **Properties**. Default follows the local preference. ANSI and IEC stay with the instance on save, reopen, undo and redo. Changes leave ratings, review, sourcing and board geometry intact.

| Family group | ANSI convention | IEC convention |
| --- | --- | --- |
| Fixed resistor, potentiometer, trimmer, NTC, PTC, LDR, MOV | Zigzag | Hollow rectangle |
| Electrolytic, tantalum and supercapacitor | Curved negative plate | Straight plates with explicit polarity |
| Fuse and resettable fuse | Wavy element | Struck rectangle |
| SPST, pushbutton, SPDT, DPDT, DIP switch bank | Contact circles | Plain contacts and pushbutton linkage |
| Three relay modules | Winding and contact circles | Rectangular coil and plain contacts |
| Ten single logic gates | Distinctive outlines | Rectangles marked &amp;, ≥1, =1 or 1 |

While placing an eligible part, press **Tab**, set **Mode** and resume to use that choice for repeated placements. The selector is hidden for a shared drawing. A locally edited drawing keeps its primitives. The [direct print snapshot](../adr/0132-schematic-print-modes.md) applies the active preference to inherited symbols. Jobs and CLI use ANSI for inherited symbols. Set an explicit mode for consistent presentation across those paths.

These 30 families have two presentations. The other 68 retain shared artwork, including nonpolarized capacitors and package-level logic ICs. No selector appears for shared artwork. Inversion bubbles and control marks remain visible on applicable gates. Imported and custom components retain their authored artwork. **Make custom copy** freezes the chosen presentation.

MCP search returns `alternate_modes`. Use `spec.mode` on placement or edit, or call `eda.schematic_set_symbol_mode` with `component_id`, `expected_revision` and `mode` for a graphical change only. The values are `inherit`, `ansi` and `iec`. See [ADR 0033](../adr/0033-generic-symbol-modes.md).

Public sources reviewed 2026-12-16 include [Altium display modes](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol), [TI rectangular logic example](https://www.ti.com/lit/ds/symlink/sn74as832b.pdf) and [symbol convention examples](https://utilitiesbunker.com/kb/schematic-symbols-chart). The local grouping is a drawing convention. Rectangular logic symbols occur in both IEEE and IEC references.

### TRIAC drawing · 2026-12-17

The generic TRIAC shares one drawing across ANSI and IEC. Two opposing solid triangles span the terminal bars. Pin 1 is MT1 on the right, pin 2 is MT2 on the left and pin 3 is the gate below the MT1 bar. The Atlas renders foreground fills in the stroke color. Existing project definitions retain their saved artwork and anchors.

[IEEE 315 §8.6.15](https://standards.ieee.org/ieee/315/515/) informs the geometry. Copperfold omits the enclosure and draws the gate downward per project convention. [Altium symbol documentation](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol) describes alternate display modes without prescribing this drawing. Verified the generated SVG in Chrome on Linux and tested the two modes and terminal mapping.

### Graphical pin labels · 2026-12-17

Where internal wiring identifies the terminals, show the numbers outside the body and retain names in pin data. The DIP4 transistor optocoupler uses this convention for the LED (1 A, 2 K) and isolated phototransistor (3 E, 4 C). The optical arrows are artwork. All four wire anchors and electrical types stay unchanged. Named block symbols still show names inside.

[Altium pin visibility](https://www.altium.com/documentation/knowledge-base/altium-designer/toggle-pin-names-and-numbers-visibility-across-schematics) allows independent name and designator visibility. Copperfold sets this in the template. Verified the generated Atlas SVG in Chrome on Linux and tested the four leads, anchors, names and electrical types.

### Tri-state enable · 2026-12-17

Pin 1 terminates at the top of the inversion bubble. The bubble touches the upper edge of the ANSI triangle or IEC rectangle within stroke tolerance. The wire anchor stays fixed. [Altium symbol guidance](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol) informs the negation mark. Its spacing is Copperfold geometry. Verified both Atlas drawings in Chrome on Linux and tested edge clearance and lead contact.

## Visual and dimensional review

The [0.4.0 atlas](../verification/0.4.0/generic-atlas.pdf) pairs alternate drawings and shows each footprint from above. Run `python scripts/generic_catalog.py catalog.html` for the searchable version. The engine supplies the paths, pin anchors and pad geometry. The atlas fits each drawing separately and uses simplified labels. Variable-pin families show the default pin map. Consult the [dimension table](../verification/0.4.0/footprints.md) for scale.

The review checkbox keeps the Place button in position by replacing the placeholder warning with a reminder to verify the selected device. The oscillator uses the long side between EN and GND. Existing project-owned drawings and footprints are not rewritten by this review.

### Magnetic symbols · 2026-12-16

Generic inductors and iron-core inductors have four equal semicircular turns. Transformers and common-mode chokes mirror that winding on either side of the core. Each turn is an independent stroke sampled at 32 equal angular intervals so adjacent arcs meet without a miter spike. Lead endpoints, contact order and core lines are unchanged. This geometry is a Copperfold drawing choice within the [Altium symbol authoring reference](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol) reviewed 2026-12-16.

### Battery artwork · 2026-12-16

The generic battery has four separate alternating long and short plates. Only the two external leads run horizontally along the centerline. The plus sign remains above the left lead. The single-cell symbol is independent.

### Logic and wave artwork · 2026-12-16

The ANSI two-input gate bases measure 30 units high and 15 units wide before the front curves begin. AND and NAND have a semicircular front. OR, NOR, XOR and XNOR have two circular arcs meeting at a point, a concave input arc and, for exclusive gates, a second input arc. Numbered leads end at the outer edge of the graphic and continue to the curved body as artwork. The two ANSI fuse types and the AC source use two opposite semicircles meeting at the center. IEC rectangular alternatives retain their original geometry. These proportions follow project review within the [Altium symbol drawing model](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol), reviewed 2026-12-16.

### Resettable fuse · 2026-12-16

Only the resettable fuse adds a diagonal PTC mark with short horizontal ends crossing the ANSI wave or IEC rectangle. This is a Copperfold convention informed by the [KiCad Device library](https://kicad.github.io/symbols/Device) and its Polyfuse symbol. The [Altium symbol authoring reference](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol) does not establish a particular resettable fuse drawing. Pin numbers and electrical anchors stay fixed.

### Relay coils · 2026-12-16

SPST, SPDT and DPDT generic relays use the [magnetic symbol](#magnetic-symbols--2026-12-16) winding method at half the radius for the smaller coil terminal spacing. The four semicircles face the mechanical linkage. IEC coil rectangles and all pin assignments remain unchanged.

## Footprint Wizard
See the [0.4.0 and 0.5.0 wizard milestones](../plans/footprint-wizards.md) for planned extensions and acceptance checks.

Implemented 2026-12-16. [Design rationale and Altium references](../adr/0034-generic-pad-arrays.md). The initial 61 stock patterns and 213 catalog combinations counted presets only. P1B adds a QFN16 stock pattern and [dimension-driven physical variants](parametric-packaging.md) outside the raw array editor.

1. Open **Components → Generic Components → Pin header → Footprint Wizard**. Set Columns to 5, Rows to 2, both pitches to 2.54 mm and numbering to **By column**. Inspect pins 1, 3, 5, 7, 9 along the top. Selecting a pad highlights its pin. The pitch shortcuts change both spacings without resizing the land or drill.
2. Choose **+ Array** to add a bank. Adjust the center, first designator and increment. One column and one row give a single pad. A non-plated hole bank adds mechanical holes without adding pins. SOT-23 variants use two banks. **Remove** drops the current bank. **Use standard package** drops the draft arrays. Cancel or Esc leaves the project unchanged.
3. Check dimensions against the exact part and review the mapping. Choose **Place**, click the sheet and press Esc. After saving, return through **Properties → Configure Generic**. Recheck ratings and ordering identity after edits. **Apply** retains the symbol for compatible pin inventories. Review changes through **Design → Update PCB** before modifying the board. A change in electrical inventory requires replacement.
4. **Make custom copy** gives an independent, freely editable component. It retains the materialized geometry and leaves array editing behind.

### Geometry and limits

- 1–16 arrays, at most 1,024 positions including holes, with at least one electrical pad. Fixed families require the exact numbered pad set. Headers, socket strips and terminals derive their pins from array order. The first designator is a positive integer optionally preceded by up to eight ASCII letters. Numbering increments within each array. Leading zeros are normalized.
- Local X points right and Y up. By row starts at upper left and runs right. By column starts at upper left and runs down. Snake modes reverse every alternate pass. Counterclockwise requires two columns or two rows. It starts down the left column or along the bottom row. Mirror X reverses local X before counterclockwise rotation in 90° increments, then the center offset is applied.
- Dimensions are in mm with 0.001 mm input resolution. Pad width and height range from 0.05 to 50 mm. Drill diameter ranges from 0.1 to 50 mm. Plated slots use drill as their minor diameter. Non-plated holes are round. Zero slot length means no slot. Zero corner radius selects the default rounded-rectangle radius. Rectangular first pad overrides that pad's shape.
- Envelope checks reject touching or overlapping bounding rectangles, even where rounded corners could fit. The wizard enforces at least 0.125 mm nominal drill margin per side and ±500 mm bounds. Board DRC and device-specific verification still apply. Optional body dimensions generate assembly, courtyard and silk references. Verify the housing and mating direction. STEP generation and IPC calculations are separate work.

### API and interactive atlas

Search with `eda.generic_search`. Each row includes `array_preset`. Copy that list into `spec.arrays` or provide a list of partial objects using the [PadArray fields](../../crates/eda-model/src/schematic.rs). Retain a valid catalog package as fallback. Omitted fields use the single 2.54 mm pitch plated header pad defaults. Use `eda.generic_preview` with this example, then `eda.schematic_put_generic` with the same spec, target and current revision.

```json
{"spec":{"family":"header","value":"Header","package":"Row2","arrays":[{"columns":5,"rows":2,"numbering":"columns","pitch_x_um":2540,"pitch_y_um":2540}]}}
```

Round locks height to width. Oval uses semicircular ends and becomes circular at equal dimensions. Rectangular first pad overrides the shape on the first pad of each bank.

[U08](retro-u08-arrays.md) · 2026-12-22. A rectangular first pad means the first populated pad in each bank. The small silk line on manual patterns without a package body locates electrical 1 across the entire pattern, then A1, otherwise the first populated electrical contact. An enclosed terminal may have no clear exterior path. Check the omission notice and use the numbered mapping. Existing project footprints keep their saved artwork until deliberately reconfigured and transferred via ECO. See [ADR 0133](../adr/0133-manual-terminal-marks.md).

The HTML atlas is a standalone simulator. Browse 21 footprint cards. Related sizes share a selector. Select **Footprint Wizard** or **Customize** on a pattern. Searching an exact preset or following a symbol link selects that size. The print view retains all 61 diagrams when unfiltered. Expand **Array settings for MCP** to copy the array list. The page has no live project connection. Its geometric preview cannot check the symbol mapping or board rules. Run `python scripts/verify_array_wizard.py` with Chrome or Chromium to compare its placement calculations with the engine.

### Extended array placement · 2026-12-16

[Altium Paste Array](https://www.altium.com/documentation/altium-designer/pcb/placement-editing-techniques) documents angular spacing and item rotation. In Copperfold choose **Circular** on a bank. Count uses `columns`, radius uses `ring_um` and one row follows the original center. Start is measured from +X. A zero step distributes a complete turn evenly. Negative steps run clockwise. MCP uses signed thousandths of a degree in `start_mdeg` and `spacing_mdeg`. Rotate items follows angular increments from site 1, including omitted sites. Check the first populated rectangular pad after omissions. It also needs a quarter-turn orientation. Native lands and slots are axis aligned, so only round unslotted pads or holes allow arbitrary increments with this option. Fixed orientation accepts any angle. Mirror and bank rotation apply last.

Under **Stagger, omitted sites and pad names**, offset every second row by `stagger_x_um` and every second column by `stagger_y_um`. The center refers to the unshifted grid. Enter `omit` as comma or space separated one-based sites in row order before transforms, or in angular order for rings. Sequential numbering reserves omitted numbers in traversal order (1, 2, 4 after omitting site 3 in a single row). BGA names use physical coordinates, row letters ABCDEFGHJKLMNPRTUVWY, then AA, AB and so on. Explicit `names` override sequential numbering with one unique alphanumeric or underscore designator per populated site in traversal order. Names and BGA mode are mutually exclusive. The first-pad shape applies to the first populated site. Fixed symbol mappings continue to require exactly pads 1 through N.

The 1,024-site budget includes holes and omitted sites. New settings default off and are omitted from the original recipe hash when unused. No saved footprint is regenerated on load.

### Package artwork · 2026-12-16

Enable **Package body** for a round or rectangular housing. Enter actual dimensions, body center, silk gap and courtyard expansion in mm. The [mechanical paths](../adr/0035-footprint-artwork.md) appear in blue (assembly) and green (courtyard). White shows the printable outline offset 0.15 mm from the body. Round outlines use 64 chords. Silk stroke width is 0.15 mm. The gap is measured from pad and hole envelopes to the stroke edge. The generator trims segments and blocks placement when the entire perimeter disappears. Correct the inputs or cancel to retain the project. Mask expansion and neighboring objects still require board checks.

The triangle identifies pad 1, then A1, then the first populated land. A plus or minus always refers to the first populated electrical land. For example, a radial electrolytic with pads numbered 2 then 1 takes a minus on the first land. Copperfold rejects a direct conflict with the mapped symbol’s + or − name. Verify the actual part and mounting side yourself. The browser wizard has no symbol mapping.

A package mark appears beyond the combined envelope in a clear direction. If all sides are blocked, choose **No mark** or change the pattern. Reopening a saved definition preserves its original artwork. [U09](retro-u09-guides.md) · [ADR 0134](../adr/0134-package-mark-validation.md), 2026-12-22. The rectangular courtyard expands the union of the housing, pad and bore bounds. Printed marks can extend outside it. Check mating clearance and marks against the actual part.

For MCP use `spec.arrays[0].body` with `width_um`, `height_um`, `x_um`, `y_um`, `round`, `courtyard_um`, `clearance_um` and `mark` (none, pin_one, positive or negative). Settings apply in footprint coordinates. See [ADR 0035](../adr/0035-footprint-artwork.md).

### Guided patterns

Reviewed 2026-12-16 against the public [Altium Footprint Wizard](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint). This is the direct-dimension workflow. Copperfold adapts the pattern pages to a live form inside the generic component dialog. The standalone PCB library Tools command and IPC calculations are tracked separately in the [roadmap](../plans/footprint-wizards.md).

Select **Footprint Wizard → Pattern**. Choosing a different guide replaces the draft with nominal dimensions. Check the selected device drawing before accepting any values. The choices depend on contact inventory. An available choice establishes a possible numbered mapping, without establishing that the device is sold in that package.

| Pattern | Inputs and top-view numbering |
| --- | --- |
| Pin header and socket strip | Dynamic columns and rows, independent pitches. Number down each column from upper left. |
| Terminal block | Dynamic count, default 5.08 mm pitch, individual housing width, height and offsets. |
| Axial and radial | Fixed pair, lead spacing, diameter and drill. Radial starts round. Positive first pad is suggested for polarized capacitors and cells. Review polarity manually. |
| SIP | Single row, pin 1 at left. Fixed symbols retain count. Dynamic strips can change count. |
| DIP | Fixed even count from the symbol. Span is between row centers. Start upper left, travel down the left and up the right. |
| SOIC, SOP and TSSOP | Same ordering as DIP. Specify center span, pitch, land length across the span and land width along the row. |

Changing contact dimensions adjusts axes that still match the nominal housing suggestion. An explicit different value stays fixed. Body dimensions and offsets remain independently editable. **Edit as arrays** keeps the geometry and removes the guide constraints. **Use standard package** discards the draft. Cancel or Esc abandons pending changes. Review the mapping, place and save. Reopen with **Properties → Configure Generic** and apply board changes through ECO.

The offline atlas **Guided package** menu offers all ten examples independent of a schematic and supports changing the example pin count. MCP returns ready-to-edit `guided_presets` per search result. Send one entry inside `spec.arrays` with its body and guide fields intact. MCP dimensions are explicit. Remove `guide` for manual changes to topology, numbering or construction.

### Named preset compatibility · 2026-12-16

Each stock name resolves to one or more pad arrays. The package selector, Components search, offline atlas, MCP, guided forms and manual arrays use one engine for geometry. The named choices are shortcuts. For example, select **Pin header → Footprint Wizard → Pattern → Pin header** and enter 24 columns for a strip beyond the named sizes. The 1,024-site budget and geometric bounds still apply. A matching axial or radial guide takes the selected preset's lead spacing, land diameter and drill. Review the suggested body and polarity separately.

Stock parts keep their names, IDs, pad IDs, corner styles and historical mark placement. The stock footprint retains its catalog binding. Opening the editor seeds it directly from the named parameters. Applying a custom array creates a separate definition under [ADR 0034](../adr/0034-generic-pad-arrays.md). Existing projects need no migration. Editing one instance does not replace other parts that use the same pattern. The compatibility tests compare all 61 original presets with [the RC3 baseline](../verification/0.4.0/stock-patterns.sha256).

### Earlier stock drawings · 2026-12-22

[Terminal contract](retro-v18-terminals.md) · [Identity decision](../adr/0146-stock-terminals.md). In a project with a recognized earlier TRIAC, optocoupler or tri-state buffer, placing from Generic Components adds the current drawing. Placing a saved project part or configuring its instance retains its own symbol. Existing artwork and attached wires stay put. Review any conflict with custom terminals or land geometry before replacing a definition. A shared model attachment alone does not change land geometry.
