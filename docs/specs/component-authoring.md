# Custom components

Development target 0.3.0 · first supported subset · 2026-12-14

The Component Editor creates a single-unit part in the current project. A symbol and a footprint are required. The optional 3D bodies and simulation definition travel with the part. No provider account or external library manager is required.

## Make and place a part

1. Open **File → New → Component** or **Components → New Component**. Set a unique name and a letter prefix such as U, R or J. The two-pin starting geometry is illustrative. Check every dimension against the package drawing.
2. In **Symbol**, move the two pins with Select or use Place Pin to add more. Click successive pin positions. Right-click or Escape ends placement. The table edits number, name, electrical type, position and required status. Use Line or Rectangle with two clicks. Expand Symbol artwork to change vertices or widths or remove the starting outline.
3. In **PCB Footprint**, name the package. Place Pad initially uses the next unmatched pin number and copies the most recent pad dimensions. Select and drag centers on the grid or enter exact coordinates. A positive drill produces a plated through-hole. Zero makes a top surface land. Choose circular, rectangular, rounded rectangular or obround geometry. Draw top overlay lines and rectangles as needed. Dimension controls are in millimeters.
4. In **3D Body**, add a box or select Cylinder. X and Y locate its base center relative to the footprint origin. Z is the standoff from the mounting face. Enter size and height. Drag the view to rotate it. **Export STL** writes the individual closed solids in millimeters. Overlapping volumes are not combined. Alternatively, use **Load STEP** to attach a manufacturer model. See [alignment and board-level checks](mechanical.md).
5. In **Simulation Model**, enter a supported SPICE model or start with the resistor example. Supply the symbol pin numbers in the displayed terminal order, separated by spaces. Blank source removes the model. The [simulation restrictions](simulation.md) still apply. These assignments initialize the experiment. Review source, terminal order, physical pin functions and operating limits separately. The experiment editor highlights deviations from supplied mapping hints, including reviewed assignments. A file without hints cannot provide this check.
6. Open **Pin Mapping**. Confirm that each pin has the intended pad and model terminal. Validation catches missing or duplicate numbers, overlapping pads, invalid dimensions and invalid model assignments. It cannot determine whether the actual part matches the drawing.
7. **Save to Project** or Ctrl+S submits a single editor transaction. Use **Save All** in the main window to persist both libraries. Find the part in Components and double-click to place. Review **Project → Update PCB Document** to transfer it.

## Edit, recover and reuse

Right-click an authored part in Components and select **Edit Component**. The draft has Undo and Redo. Cancel offers to discard changed drafts. After applying, use the normal project Undo. An edit based on an obsolete part revision is rejected. Once used, pin and footprint changes require **Save as Copy**, which starts an independently identified draft. Save it and replace instances deliberately. Existing experiments keep their own model snapshots.

**Export Part** writes a portable JSON `.edapart` file. **Components → Open Part** validates and opens a new independent draft. Choose a unique name in the destination project. Use new filenames when exporting. Project commits include the native libraries. Copies exported separately require separate version control.

## Reference and deliberate scope

Public Altium documentation consulted 2026-12-14 covers [single component editing](https://www.altium.com/documentation/altium-designer/components-libraries/single-component-editing), [creating a schematic symbol](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol), [creating a footprint and 3D bodies](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint) and [creating simulation models](https://www.altium.com/documentation/altium-designer/circuit-simulation/creating-simulation-model).

Copperfold combines related models and their pin review in a local modal editor. Altium's Workspace release and separate library document lifecycles are outside this subset. The two-pin starter, local copy rule, simplified previews, STL output and portable part format are Copperfold choices. Multipart authoring, editing provider definitions in place, freeform extrusions, STEP editing, detailed mask and paste overrides, simulation model families and automatic propagation through placed designs remain open.
