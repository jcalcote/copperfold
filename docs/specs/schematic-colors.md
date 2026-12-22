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
PCB-originated back annotation, patterned overrides and
direct pin-to-pin connections without wires are outside this subset.

## Public references reviewed 2026-12-15

Altium documents [symbol construction](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol),
[placed component Local Colors](https://www.altium.com/documentation/altium-designer/schematic/placed-components),
[schematic preferences](https://www.altium.com/documentation/altium-designer/preferences/schematic),
[connectivity objects](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity)
and [net color commands, F5 and ECO transfer](https://www.altium.com/documentation/altium-designer/sch-pcb/using-net-highlight-color).
The yellow comes from a [published example](https://files.doc.altium.com/sites/default/files/wiki_attachments/324497/Schematic_Symbol_Examples_AD20.webp).
The grouped palette and source recovery tool are Copperfold choices.

## Symbol fill normalization

Copperfold extension. Altium documents [multiple library sources](https://www.altium.com/documentation/altium-designer/schematic/components-file-based-database-libraries),
[bulk editing](https://www.altium.com/documentation/altium-designer/editing-multiple-design-objects)
and Local Colors (reviewed 2026-12-15). We found no documented automatic
body recognition workflow. This optional command operates on the project
library offline. It requires no original source files.

### Edit one definition

In Components, right-click a symbol and choose **Edit Symbol Appearance…**.
Choose a unit for a multi-part symbol. Click a line in Preview or use the
Graphic list. Choose **Outline only**, **Body fill** (behind internal
artwork) or **Solid ink**. A fill needs at least three points and a valid
boundary. Set optional colors or inherit the palette. **Reset symbol**
discards edits to that row. Apply updates all placements of that definition.
The placement list marks Local Colors overrides. The preview shows the
library appearance. Per-placement colors still take precedence on the sheet.

### Review the project

1. In a schematic editor choose **Tools → Normalize Symbol Fills…**. Return
   from a compiled channel to the editor first.
2. Review Original and Preview for each proposed definition. The list shows
   placement counts. Search by name or designator. The check box controls
   inclusion independently of which row is displayed.
3. **Check suggested** includes inferred bodies. **Check hollow** explicitly
   opts in to eligible source hollows and nonrectangular joined bodies. Both buttons
   operate on search matches. **Uncheck all** clears the entire selection.
   Hidden checked rows count toward Apply and trigger a warning.
4. **Apply** commits all included changes together. **Cancel** or Esc drops
   the review. If the project changes, cancel and reopen to regenerate
   proposals. Ctrl+Z and Ctrl+Y undo and redo the applied batch. Save All
   persists it.

Resistors are excluded from suggestions, Check hollow and source fill recovery.
Use the fixed resistor identity or an R prefix (including R?, R followed by
digits and lowercase equivalents). The fallback drawing also checks the
placed designator. Unusual library prefixes can escape detection. Existing
fills are retained and explicit manual styling remains available. This is
a Copperfold normalization rule for IEC artwork. The [Altium tutorial
illustration](https://files.doc.altium.com/sites/default/files/wiki_attachments/323237/Tutorial_SCH_Wired.webp)
reviewed 2026-12-15 shows zigzag resistors.

Automatic suggestions require one closed, axis-aligned rectangle with at
least two visible pin anchors outside and aligned with its sides. The
outline may be a single path or separate strokes. For separate strokes,
trace a loop from the uppermost of the leftmost artwork points. It must
be a stroke endpoint. Follow exact endpoint pairs in either direction.
Require uniform style, a valid boundary of at most 2,048 vertices, all
visible pin leads ending on the boundary and other artwork vertices inside
or on it. Open gaps, ambiguous joins and crossing loops do not qualify.

The editor presents joined sides as a single graphic. Nonrectangular joined
outlines are offered unchecked for review. Retain each source stroke and
paint the shared interior first. Removing the fill restores separate visible
outlines and records that choice. Existing styles, complex contours and
multiple competing rectangles require manual review. No shape is invented
where there are no library primitives. A preview cannot prove
the original intent of legacy artwork. Source-matched recovery remains
available separately for KiCad.

### Reimport and regression tests

A local style survives reimport by graphic ID, width and matching contour,
allowing equivalent duplicate closing points. A digest-only change can be
accepted for a styled symbol if the remaining definition still matches.
Changed geometry or incompatible definitions stop import. Refreshing a
catalog alone does not rewrite the project. See [ADR 0030](../adr/0030-symbol-style-review.md).

For local corpus testing use a temporary directory outside the repository.
The preview file contains library artwork. Keep it local.

```sh
work=$(mktemp -d)
python3 scripts/check_kicad_corpus.py --report "$work/report" --previews "$work/drawings"
CF_SYMBOL_PREVIEWS="$work/drawings" cargo test -p copperfold preview_corpus -- --ignored --nocapture
CF_LIBREPCB=/path/to/local/collection cargo test -p copperfold preview_librepcb -- --ignored --nocapture
```

The first rendering test removes known backgrounds in memory and compares
the proposed primitive with the source. Both rendering tests tessellate the
previews and check mesh indices and finite positions. [Results](workflow-matrix.md#2026-12-15--mixed-library-symbol-normalization)

## U04 · Forward color transfer and recovery

[Public sources and audit decisions](retro-u04-styles.md) checked 2026-12-22. Use **Project → Project Options → Comparator → Compare net colors** and **ECO Generation → Generate net color changes**. Both must be enabled to send schematic colors to the board. Save All persists these project settings. Both default on. F5 remains a visibility control. On the schematic, **View → Show Net Color Override** and **Preferences → Schematic → Graphical Editing** control the same display setting. Use **View Configuration** on the PCB. The connection lines retain their colors when overrides on routed features are hidden.

Explicit object styles print independently of editor net highlighting. Color edits support Undo in Copperfold. All transferred net overrides are displayed together. AD's per-net display choice, PCB color editing, reverse synchronization, patterns and additional targets are tracked in DC-183 through DC-186. A wire between sheet symbols can carry a color in Copperfold without a separate label if its compiled identity resolves unambiguously.

A change of recovery source invalidates the previous scan. Review exclusions before applying. Ambiguous embedded symbol definitions cannot authorize recovery. Use the shared outline controls for a filled frame composed of multiple strokes. Preserve its original stroke IDs. Render the common fill before inner graphics, including other background fills. Read-only inspection must leave the committed artwork unchanged.

When comparison or ECO generation excludes color changes, the ECO dialog identifies that exclusion. An empty list in that state cannot be taken as proof that board and schematic colors match.

## Indexed bus overrides · 2026-12-22

[Set Net Colors](https://www.altium.com/documentation/altium-designer/sch-pcb/using-net-highlight-color). Choose a color and click a labeled trunk to color its linked sections, entries and resolved members. Applying another color to one member changes that member separately. F5 hides or restores the override without deleting it. Clear the override to see the base line style again. A PCB receives only scalar net assignments. See [V02](retro-v02-buses.md).
