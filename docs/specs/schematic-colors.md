# Schematic colors

## Reading and editing a sheet

- **Preferences → Schematic → Colors** controls the desktop palette. Use a swatch
  or six hex digits, optionally prefixed with `#`. Restore page defaults resets
  this page. Preferences do not dirty a design.
- The initial sheet is #FFFCF9. Body backgrounds use #FFFFAF with #800000
  outlines. Artwork is blue, pins and pin text black, wires, junctions,
  designators and values navy, and net labels and power symbols dark red.
  These are Copperfold defaults inferred from examples, not a mandatory library
  palette. Color alone never denotes a pin's electrical role.
- Draw background primitives before internal detail. Preserve explicit line
  and fill colors and intentional open or hollow geometry. Use the same symbol
  styles in previews and on the canvas. Edit a graphic in the component
  editor to change the library definition. Use **Properties → Local Colors**
  for lines, pins and fill of one placement. Fill color only affects filled
  geometry. Wire and label properties override individual primitives.
  Selection feedback is transient.
- For older imports use **Tools → Restore KiCad Symbol Fills…**. Supply the
  original KiCad project, ZIP or package directory, scan, review checked
  symbols and restore. Matching requires symbol and graphic identity, source
  revision, width and vertex agreement allowing a duplicate closing point.
  Skip restyled graphics. Undo restores the old library in one step.
  Save All to persist. Entirely missing geometry cannot be recovered this way.

## Highlighting a circuit

Choose **View → Set Net Colors**, pick a preset or custom color and click
successive wires. Pins, labels, ports and sheet entries can also target a
wired net. A crosshair and hover preview identify the tool. Right-click or
Esc finishes. When hidden, confirm enabling the override or cancel. Clear
Net Color uses the same tool. Clear All Net Colors removes all assignments.
**F5** toggles visibility separately in each editor without erasing assignments.

A highlight follows connected branches across sheets. Select the compiled
channel to target one occurrence of a repeated child. See [ADR 0029](../adr/0029-schematic-colors.md)
for merge and split rules. **Design → Update PCB Document** compares net
colors including clears. Validate and execute the ECO to update PCB display
for connections and routed copper. Ordinary object colors stay on the sheet.
PCB-originated back annotation, patterned overrides, bus coloring and
direct pin-to-pin connections without wires are outside this subset.

## Public references reviewed 2026-12-15

Altium documents [symbol construction](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol),
[placed component Local Colors](https://www.altium.com/documentation/altium-designer/schematic/placed-components),
[schematic preferences](https://www.altium.com/documentation/altium-designer/preferences/schematic),
[connectivity objects](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity)
and [net color commands, F5 and ECO transfer](https://www.altium.com/documentation/altium-designer/sch-pcb/using-net-highlight-color).
The yellow comes from a [published example](https://files.doc.altium.com/sites/default/files/wiki_attachments/324497/Schematic_Symbol_Examples_AD20.webp).
The grouped palette and source recovery tool are Copperfold choices.

## Planned symbol fill normalization

Approved direction, implementation pending. Copperfold combines artwork from
independent providers. Altium documents [multiple library sources](https://www.altium.com/documentation/altium-designer/schematic/components-file-based-database-libraries),
[bulk editing](https://www.altium.com/documentation/altium-designer/editing-multiple-design-objects)
and Local Colors (links reviewed 2026-12-15). We found no documented automatic
body recognition workflow. The following optional extension preserves manual editing.

1. **Edit one imported symbol.** Expose the existing outline, body fill and solid
   ink choices on project library graphics regardless of origin. Preview all
   affected placements. Keep source files and per-placement colors intact.
2. **Find likely bodies.** Start with unambiguous enclosing outlines on a mixed
   supplier fixture. Respect explicit hollow and styled artwork. Skip ambiguous
   shapes, pin bubbles and internal details. Report skipped cases and reasons.
3. **Review a project.** Show before and after by symbol, affected placement
   counts and selectable proposals. Cancel without mutation or apply the
   selection as one undoable change. Reject stale previews.
4. **Protect decisions across refresh.** Retain local choices on unchanged
   primitives. Flag changed geometry for review. Never silently restore a fill
   that a designer intentionally removed.
5. **Verify across libraries.** Exercise native, LibrePCB, EasyEDA and KiCad
   symbols, including multi-unit parts. Compare rendered samples and count
   false positives and missed bodies separately from import success.
