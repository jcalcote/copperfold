# Schematic symbol rendering

See [Schematic colors](schematic-colors.md) for primitive styles, fill recovery and drawing order.
## Pin annotations

Public Altium Designer documentation reviewed 2026-12-06. The Symbols section of Pin Properties defines four positions relative to the component outline. Each position takes one optional mark, and a pin can use several positions together. The schematic query reference enumerates the choices. Electrical type drives ERC independently. [Creating a Schematic Symbol, Pin Properties and Pin Symbol Line Width](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol) · [Schematic query fields, PinIeeeSymbol entries](https://www.altium.com/documentation/altium-designer/schematic/query-functions/fields)

| Position | Documented choices in addition to an empty position |
| --- | --- |
| Inside | Schmitt, pulse, shift left, high current, high impedance (HiZ), postponed output, open output, open collector or open emitter (each with an optional pull-up variant) |
| Inside Edge | Clock |
| Outside Edge | Dot (inversion bubble), active-low input, active-low output |
| Outside | Analog or digital signal in, signal flow left to right, right to left or bidirectional, and the “Not Logic Connection” mark |

### Drawing contract

- The wire attaches at the pin's electrical endpoint. Locate edge marks at the other end of the lead, where it meets the body. Draw a clock wedge pointing inward. Draw an inversion bubble tangent to the outside of the body and terminate the visible lead at the bubble. Its center stays clear.
- A falling-edge clock can carry both marks. Rotating or mirroring the component transforms both around the same anchor as the pin. The schematic and library preview should agree on the side of the body and the direction of the marks.
- Preserve each explicitly declared mark across native save and reopen. Changing a graphical mark alone preserves net connectivity, electrical type, pin identity and pad binding. An active-low name overbar is a separate text property. A name such as RESET or a pin role such as input is insufficient to infer a bubble.
- Apply pin name and designator visibility independently. Use the existing screen-relative rules for legible horizontal and vertical numbers. Altium also documents per-pin text overrides and a line-width setting for marks. The Pin Properties guide gives two widths for the UI, while the query reference recognizes four values. The exact physical stroke widths, glyph dimensions and spacing remain open. [Copperfold pin text placement](ui.md#read-pin-numbers-on-a-schematic-symbol) · [Altium pin properties](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol)

Altium also documents 34 separately placeable IEEE graphics in the schematic library editor. A library author can position, size and orient such a graphic on the body of a component. These are non-electrical drawing objects. Their geometry and coverage are a separate part of the rendering specification. [Adding IEEE Symbols](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol#adding-ieee-symbols)

## Implementation and first acceptance fixtures

The KiCad package importer accepts line, clock, inverted, inverted-clock, active-low input and active-low output pin graphics. Hidden non-power pins carry their source role and remain invisible on the sheet. The ESP32-C3 shows clock wedges on XTAL_N and XTAL_P. A native pin can retain an outside inversion bubble while its inside clock wedge is stored as artwork. Imported whole-name KiCad negation (for example, `~{OE}`) displays as an overbar on the schematic. Partial name negation remains open. Native editing of the four annotation positions and the remaining marks are open. [Importer](../../crates/eda-engine/src/library/kicad/geometry.rs) · [ESP32-C3 evidence](workflow-matrix.md#snapmagic-downloaded-part-import)

| Project-owned fixture | Acceptance check |
| --- | --- |
| Single NOR gate with an explicit output bubble | Preview and place. The bubble touches the output side of the body, the inputs have plain leads, and a wire attaches at the original output endpoint. |
| Clocked component with an active-low reset and a falling-edge clock | Reset shows an outside bubble. The clock shows both an inside wedge and an outside bubble. Verify all four orientations and a mirrored placement. |
| Same fixture saved and reopened | Verify marks, pin numbers and names in the desktop, then check that wired pins still compile to their expected nets and map to the same pads through ECO. |

Use the single gate to test annotation rendering independently of multi-unit package support. Exact glyph geometry beyond the documented anchors needs a cited drawing or a labeled Copperfold design choice before a visual match is claimed.

## Logic package checks, 2026-12-06

All seven designer-downloaded KiCad ZIPs and the independently sourced NOR fixture imported, placed and transferred through ECO on a disposable Linux project. The reopened sheet showed the rounded AND body and the NOR output bubble. Use **Components → Import Library Part… → Import from File → Folder…** to open the [KiCad NOR fixture](../../fixtures/libraries/kicad-74lvc1g02). [Desktop comparison](../verification/library-import/logic-gates.jpg)

| Source part | What the inspected symbol actually exercises |
| --- | --- |
| ROHM BU4S81G2-TR | AND body constructed with two arcs inside a rectangle. Five ordinary leads. |
| KiCad 74LVC1G02 | Three arcs define the NOR body. Pin 4 carries an explicit inversion mark. Wiring its external hotspot assigned PCB pad 4 to NOR_OUT. |
| SnapMagic 74HC02N | One rectangular 14-pin symbol for the entire quad NOR. The four output leads 1Y–4Y are plain. The semicircular notch belongs to the DIP footprint silkscreen. |
| SN74HC138D | Plain leads. Enable names G2A and G2B have overbar markup. The eight output names have no negation markup. |
| SN74LVC1G125DBVR | OE has overbar markup. The output has an ordinary lead and output role. |
| SN74LVC1G14DBVR | Rectangular body and plain leads. The source omits schematic pin 1. ECO retained all five physical pads with pad 1 unassigned. TI identifies DBV pin 1 as N.C. [Manufacturer pinout](https://www.ti.com/lit/ds/symlink/sn74lvc1g14.pdf#page=3) |
| CD4040BE | The counter's INPUT_PULSE has a plain lead. The combined wedge and bubble is exercised by a project-authored regression case. |
| ESP32-C3 and 1N4148 | Existing clock and passive-pin controls. |

Schmitt, high-impedance and active-low edge glyphs require separate source examples that explicitly encode them. A device function alone cannot establish how its symbol should render.

## Imported symbol drawings · 2026-12-10

KiCad circles retain their center, radius, four axial extrema and stroke width. Curve segments follow the existing 0.005 mm sagitta tolerance. Foreground-filled circles and simple polylines use the native filled polygon. A hollow drawn circle is ordinary artwork even when placed beside a pin. Electrical inversion continues to require the source pin annotation.

Plain body text retains the source string, position, size, justification and quarter-turn. The schematic and preview use the same proportional desktop font. Placing, rotating or mirroring a part transforms the anchor, with text kept readable along the transformed axis. KiCad body text supports subscripts, superscripts, overbars, bold and italic. Subscripts and superscripts use 70% of the base font height. An overbar follows its selected characters, including a scripted span. Bold uses a second, slightly offset impression of the bundled font. Nested script levels, variable substitution, named typefaces and unequal width/height sizes remain open.

Simple concave foreground contours retain their editable perimeter. The desktop triangulates the interior and strokes the perimeter once, including during rotation and mirroring. The importer checks concave boundaries up to 2,048 vertices for intersections. A retraced stem on a filled contact symbol retains a separate outline along its source path. Holes and crossing fills remain unsupported. Altium documents graphical primitives and text as part of symbol creation. [Altium symbol creation](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol) · [KiCad source geometry](https://dev-docs.kicad.org/en/file-formats/sexpr-intro/)

## Moving schematic text

Reviewed [Altium schematic parameters](https://www.altium.com/documentation/altium-designer/schematic/parameters) on 2026-12-15 for direct parameter dragging and automatic placement. Copperfold maps the visible component comment to the value.

In Select mode, grab the designator or value anywhere on its visible text. The pointer changes to a hand. The text center snaps to the schematic grid during the drag. Release over the canvas to commit one undoable change. Escape cancels. Double-click the text for field Properties. Set the sheet-space center in mm or mil, choose a quarter turn and use **Apply Position**. **Auto-position** restores the default for that field. During pickup Space rotates counterclockwise and Shift+Space rotates clockwise. A manual field follows its owner's position and orientation without mirroring glyphs. Automatic text and older saved offsets with no authored angle stay upright. Enable **Mark Manual Parameters** to see manual placements in the editor. Pin annotations remain fixed. Arbitrary component parameters remain open.

[U02 contract and public sources](retro-u02-captions.md) reviewed 2026-12-22. [Orientation policy](../adr/0130-manual-caption-rotation.md).

The same gesture moves a [power caption](power-ports.md). Ordinary net labels retain their electrical drag behavior.

Hold **Ctrl+Shift** before or during a caption drag to temporarily bypass the snap grid. Release the mouse first for free placement, or release either key first to resume snapping. The preview follows the current modifier state. The mouse release determines the final position. This follows the Grids table in [Altium's schematic shortcut reference](https://www.altium.com/documentation/altium-designer/shortcut-keys/schematic-editors), reviewed 2026-12-15. The override applies to designators, values and power or flag captions. It leaves the sheet grid and electrical dragging unchanged.

## Zoom and legibility

Reviewed [Altium placed component properties](https://www.altium.com/documentation/altium-designer/schematic/placed-components) and [parameter positioning](https://www.altium.com/documentation/altium-designer/schematic/parameters) on 2026-12-15. Altium documents font sizes for designators and comments and supports manual placement. These pages do not specify the zoom algorithm. Copperfold uses the following rendering policy.

Keep schematic captions, pin text, power symbols and net-label layout in sheet units. Nominal font sizes in mm are 2.25 for designators, 2 for values and net labels, 1.8 for power captions and pin numbers, and 1.27 for pin names. Measure at a common reference size for hit testing and layout. Rasterize near the actual display size so page-fit letters retain fine strokes. Long strings compensate for rounding of character widths. Pixel rounding can still affect individual strokes. Automatic net labels consider adjacent geometry independently of viewport edges.

Manual text centers in existing documents stay unchanged. Previous placements made with screen-size caps may need adjustment once. Page-fit readability depends on display resolution and sheet size. Configurable font sizes remain open.
