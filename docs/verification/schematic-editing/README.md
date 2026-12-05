# Revising a wired Power IO schematic

On 2026-12-04 the Linux desktop opened disposable copies of `fixtures/power_io_routed` under X11 with software rendering. Mouse and keyboard gestures drove the editor. Session readback compared object identities, pin mappings and coordinates.

| Action | Observed result |
| --- | --- |
| Place a loose 1 kΩ resistor from Components, rotate and flip it on the cursor, then rotate it left and right after placement | R2 committed with its mirror flag set. The reverse turn restored the placed orientation. |
| Mirror a loose copy of U2 horizontally | Pins 1 and 2 appeared on the right and pin 4 on the left. Pin 5 stayed at the top. Two identical flips with a return move restored every component record, as did four in-place quarter-turns. [Numbered pins on the copy and original](mirrored-pins.png) |
| Drag J3 upward from Y = 125 to 111.5 mm | Four existing wire records changed. The PCB comparison remained empty. Ctrl-drag to the same position kept every wire vertex fixed and produced four ECO rows. Undo restored components, wires, labels, junctions and bindings exactly. Edit » Move » Move also picked up J3 with a click and placed it with the next click. |
| Box-select R1, D2, their wire and the LED_A label, then drag | Both parts and the label moved together. The internal wire moved and the two outside wires stretched. Wire count stayed constant and the PCB comparison remained empty. Edit » Move » Move Selection by X, Y also moved both origins by 2 mm within native coordinate rounding. [Selected branch after connected drag](connected-branch.png) |
| Copy and paste the branch | Escape discarded the preview without advancing the project revision. A committed paste added two parts, one wire, one label and four pin bindings. Undo removed the paste in one step. Redo restored it. |
| Save and reopen a copy containing the pasted branch and a rotated, mirrored U2 copy | The component, binding, wire, label and junction records matched the saved session. The resistor and LED copies retained their unannotated references. |

The engine regressions check rotated and mirrored pin coordinates through native serialization, reject a group drag that would short LED_A to GND, and prove that original and pasted LED_A labels join the same logical net. The MCP stdio smoke test copies a component, pastes it into the shared engine and undoes that transaction. [Regression tests](../../../crates/eda-engine/tests/schematic_selection.rs) · [MCP smoke](../../../scripts/smoke_mcp.py)

The desktop observations cover Linux. Windows passed a cross-target Cargo check. The Apple Silicon cross-check stopped in the ring dependency because the host lacks the macOS SDK header `TargetConditionals.h`.

## Selection corners after rotation

On a Power IO fixture copy, the Linux desktop placed an unconnected 1 kΩ resistor, selected it and pressed Space. Before the fix the resistor turned horizontal and the four corner marks kept their vertical arrangement. The corrected desktop framed both horizontal pin tips, then framed both vertical pin tips after an X flip during a drag and a clockwise turn on the placed selection. A headless desktop regression verifies that a mirrored resistor’s selection width and height exchange on the rotation frame and stay correct on the next frame. [Horizontal selection](selection-rotated.png) · [Flipped and rotated selection](selection-flipped-rotated.png)
