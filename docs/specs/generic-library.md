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

The [registry](../../crates/eda-engine/src/generic/catalog.rs) defines 97 families, 61 shared patterns and 213 supported combinations. The count includes different lead orders, breakout interfaces and single-package representations of multi-gate ICs. It excludes value permutations. These are original templates. They do not establish the contents of an Altium installation.

| Group | Families | Examples |
| --- | ---: | --- |
| Passives | 20 | Fixed and variable resistors, capacitors, magnetics, oscillators |
| Diodes and protection | 17 | Signal and power diodes, LEDs, fuses |
| Transistors and isolation | 15 | BJT, MOSFET, JFET, optocouplers |
| Analog and power | 13 | 555, amplifiers, regulators, source terminals |
| Logic | 12 | Single gates, quad NAND, dual flip-flop |
| Switches and relays | 8 | Push button, changeover, relay modules |
| Connectors and audio | 12 | Headers, terminal blocks, breakouts, transducers |

Open **Components → Generic Components**. Click a family tile. Examples include `20k tht`, `4k7 0603`, `100nF`, `555` and `bjt`. A package code takes precedence over a bare number. Use `1206Ω` for that resistance. Enter in the shared search field still opens Manufacturer Part Search. Generic browsing is local.

Use **Place**, move to the sheet, rotate with Space, click to place, repeat and finish with Esc. Select the placed instance and choose **Properties → Configure Generic**. Numbered pad mappings remain fixed. Changing a header contact count requires a new component. A custom copy starts an independent single-unit definition in the component editor. Its pad and symbol IDs are new. Placed instances keep their original definitions.

Use **Match resistor** for fixed resistors. Select an offer and **Use this order code and review**. Resistance, surface package code or axial mounting, maximum tolerance and minimum power are checked against the request. Verify actual pitch, voltage, temperature coefficient and other requirements manually. Only the ordering identity is copied. Numeric fields retain design requirements. After requirements change, use Match resistor again or re-enter the ordering details. MCP edits that explicitly reselect the same order must set `target.reselected_order` to true. Other families accept manual ordering details. Zero numeric ratings are unspecified. BOM columns use ppm, mW, mV, mA and ppm/K. Different value spellings can produce separate lines.

Simulation uses reviewed assignments. R, C and L use the passive parser. Illustrative models include the timer, simple transistor and logic families, relay, op amp and fixed regulator. Changing display text does not refit a model. For example, the regulator models a 5 V output with 2 V dropout. The illustrative amplifier has a fixed swing relative to its negative rail. Source terminals require a separate dashboard stimulus. Other families may require an external model. No model or design review establishes supplier qualification.

## Shared operations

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

These 30 families have two presentations. The other 67 retain shared artwork, including nonpolarized capacitors and package-level logic ICs. No selector appears for shared artwork. Inversion bubbles and control marks remain visible on applicable gates. Imported and custom components retain their authored artwork. **Make custom copy** freezes the chosen presentation.

MCP search returns `alternate_modes`. Use `spec.mode` on placement or edit, or call `eda.schematic_set_symbol_mode` with `component_id`, `expected_revision` and `mode` for a graphical change only. The values are `inherit`, `ansi` and `iec`. See [ADR 0033](../adr/0033-generic-symbol-modes.md).

Public sources reviewed 2026-12-16 include [Altium display modes](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol), [TI rectangular logic example](https://www.ti.com/lit/ds/symlink/sn74as832b.pdf) and [symbol convention examples](https://utilitiesbunker.com/kb/schematic-symbols-chart). The local grouping is a drawing convention. Rectangular logic symbols occur in both IEEE and IEC references.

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
