# Schematic symbol rendering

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

The current SnapMagic KiCad importer accepts plain and clock pin styles. It converts a clock marking to native artwork. The ESP32-C3 fixture demonstrates this on XTAL_N and XTAL_P. Inverted and inverted-clock pin styles currently produce an import error. Native editing of the four annotation positions and the remaining marks are open. [Importer](../../crates/eda-engine/src/library/snapmagic/geometry.rs) · [ESP32-C3 evidence](workflow-matrix.md#snapmagic-downloaded-part-import)

| Project-owned fixture | Acceptance check |
| --- | --- |
| Single NOR gate with an explicit output bubble | Preview and place. The bubble touches the output side of the body, the inputs have plain leads, and a wire attaches at the original output endpoint. |
| Clocked component with an active-low reset and a falling-edge clock | Reset shows an outside bubble. The clock shows both an inside wedge and an outside bubble. Verify all four orientations and a mirrored placement. |
| Same fixture saved and reopened | Verify marks, pin numbers and names in the desktop, then check that wired pins still compile to their expected nets and map to the same pads through ECO. |

Use the single gate to test annotation rendering independently of multi-unit package support. Exact glyph geometry beyond the documented anchors needs a cited drawing or a labeled Copperfold design choice before a visual match is claimed.
