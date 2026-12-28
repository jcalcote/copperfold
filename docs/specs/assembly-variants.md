# Assembly variants and placement outputs

Implemented subset, updated 2026-12-27. See [assembly publication](assembly-publication.md) for the dated references and acceptance scope.

**Project → Variants** opens Variant Management. Add a named variant, copy an existing population, edit its name and description, or delete it after confirmation. Names are unique without regard to case. Select the working variant in the manager or the Projects tree. The base design and a named variant can be inspected independently of the variant saved in the Output Job. [Altium Variant Management dialog](https://www.altium.com/documentation/altium-designer/variant-management-dialog)

Each physical package starts with its source comment and inherited population. Where imported flags disagree, the manager shows both defaults. The schematic determines purchasing and the board determines placement. Explicit fit edits apply across both. Reset restores each inherited value. [Imported assembly flags](013-m08q.md) **Not Fitted** excludes its assembly placement. **Fitted** restores it and retains a local comment. Expand **Parameter**, choose **Comment**, then **Set** to enter a deliberately empty or replacement value. **Reset to Inherited** restores the source value. **Reset to Base** clears all direct fields and keeps subscribed fields. The edits can apply to a filtered group as one transaction. Compare any two populations by fitted state and effective comment, filter by designator or comment, and use **Changed Only** to narrow the table. A single row can locate its source symbol or placed footprint.

The schematic displays varied comments and crosses unfitted symbols. The PCB editing view keeps the footprints visible and resolves visible comments using the active population. **View Configuration → Mark Not Fitted components** adds crosses on request. This optional Copperfold inspection overlay provides a 2D cue while the application lacks a 3D body view. The plotted overlay view retains the manufactured artwork. The assembly SVGs separately identify fitted and unfitted parts. [Altium design and output views](https://www.altium.com/documentation/altium-designer/variants-in-design)

**Assembly variant** in the Output Job applies to the BOM, placements, drawings and detailed variant report. A purchase BOM excludes unfitted parts by default. **Show Not Fitted in BOM** adds a Fitted column and includes those rows at zero purchase quantity. The consolidated CSV groups by symbol identity, effective comment and footprint identity, lists contributing designators and reports fitted quantities for the base and every named variant. A varied comment can move a component into another purchase group. The HTML report lists the base and effective values and fitted state, including omitted parts. [Altium BOM controls](https://www.altium.com/documentation/altium-designer/activebom/finalizing-bom)

**Pick and Place Setup** previews the exported rows and locates the footprint from its designator. Default CSV fields retain footprint-origin coordinates in mm. Optional Center X/Y are the midpoint of the extreme pad centers. Pad X/Y refer to the center of the unique pad numbered 1. Unavailable reference geometry yields empty fields. Imperial coordinates use mil. For bottom components the Y-flip option reverses reference Y and pad Y while preserving center Y and physical rotation. [Altium pick and place setup](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/assembly-data)

**Assembly Drawings** generates two millimetre-scale SVGs with the board outline, component-side pad geometry, available footprint legend, reference labels, drill bores, pad 1 markers and unfitted crosses. The bottom view mirrors the board about its outline bounds and keeps text readable. Copperfold uses SVG for the printable drawing. Print-layer composition, symbol substitution and general parameter dictionaries remain open. [Altium assembly outputs](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/assembly-data)

### Select an existing drawing group and prepare its stencil

**Project → Selected Component Variations** carries the current schematic or board component selection to the manager by physical package UUID. The initial scope contains those parts. **Show all components** restores the project-wide table. A homogeneous selection displays its effective comment. A mixed group displays `<mixed>`. Use **Set** for an explicit edit and review all targets before applying. **Copy Comparison** copies the displayed rows with both populations’ values.

Each variant starts with the base stencil policy. **Allow variation for paste mask** in Variant Management excludes stencil apertures for Not Fitted components on their actual footprint side. A copied variant inherits the policy. The active PCB view uses the inspection variant for Top Paste and Bottom Paste. The OutJob uses its own selected variant. Copper, solder mask and NC drill geometry stay common to both assemblies. Generation checks source-to-footprint correspondence before producing a population-specific stencil. [Altium variant paste settings](https://www.altium.com/documentation/altium-designer/variants-in-design)

The detailed and consolidated assembly reports use the saved project population. A named release records its source manifest revision. A base-design job producing a consolidated BOM also includes the project manifest in its document revision vector.

### Alternate manufacturer parts

Approve candidates in **ActiveBOM** for the effective design. In **Project → Variants** or the Projects project context menu choose a named variant, then use the cell drop-down or right-click a designator and choose **Set Selected As → Alternate Part**. Choose an approved manufacturer and MPN or **Clear alternate**. Ctrl+S in the manager saves the project manifest. Save the edited symbol library too if approvals changed.

An override follows the physical source and the design, manufacturer and MPN across ranking and offer changes. Repeated-sheet assignments are independent. The chooser requires exact terminal bindings on the reviewed model. An approved part without an offer retains its MPN with unavailable supplier details. Not Fitted suspends an override. Choose Fitted before selecting an alternate. Refitting rechecks the previous choice. A stale assignment blocks dependent publication until it is cleared or reapproved. A legacy design without an approved solution keeps existing catalog or generic sourcing and reports a warning. Placement and purchase quantities omit physical DNP parts by default. Showing those parts in the BOM never orders them.

### Report settings and output populations

In an Output Job add **Report → Bill of Materials** or **Assembly → Pick and Place**. Double-click the row, use **Configure** from the row or context menu, or select it and press Alt+Enter. Use comma-separated exact designators. **Clear filter** restores the full list. The BOM groups the filtered designators for one board, or lists each separately in Flat mode. Expand **All Columns** to choose and reorder fields. Required identity columns stay visible. The placement preview links designators to the board. Its Side filter survives hiding the Side field. Units always appear in coordinate headings. CSV uses commas and optional text uses tabs. Both are UTF-8. Spreadsheet formula-like text gets a leading apostrophe. Confirm with **OK**, enable the rows for a folder and save the job.

**Choose variants separately for each output** selects per-row populations, initially base. Switching modes preserves the row choices. The consolidated BOM always includes all populations. A Gerber population only affects paste when the variant permits it. Check the manifest populations for requested and applied IDs, applied names and warnings. A tagged release requires consistent population choices.

From the PCB use **File → Assembly Outputs → Generates pick and place files** or **Reports → Bill of Materials** for direct generation. Each opens on the displayed population, permits an independent selection and remembers its own settings after successful generation. Choose an empty or new folder. Direct preferences are local to this project path. Cancel leaves defaults and files unchanged. Component heights, custom parameter fields, expressions, templates and supplier pages are outside this report subset.

For individual component edits, use **eda.project_get** and inspect `result.variant_occurrences`. Supply the physical `id` in `component_ids` with the revision from that response. An old logical component ID addresses the original occurrence only. Use `{"parameter":{"name":"Finish","value":""}}` for explicit blank, null for inheritance, or `"toggle"` to invert each target. For example, supply an alternate to **eda.variant_set_components** with the ActiveBOM design UUID, manufacturer, MPN and current source designator in the change object. Set alternate to null to clear it. **eda.outputs_edit** supports the following edit objects.

```json
[
  {"action":"set_separate","separate":true},
  {"action":"set_population","generator":"bom","variant_id":null},
  {"action":"configure_report","generator":"bom","report":{"designators":["R1"],"flat":true},"flags":["bom_not_fitted"]},
  {"action":"configure_report","generator":"pick_place","report":{"text":true,"show_units":true,"space":true,"bottom":true},"flags":["placement_centers","placement_pad_one","flip_bottom_y"]}
]
```

Submit each edit separately with the current revision. Report edits replace the row settings, including flags. Empty columns select all enabled fields. Supply coordinate names without unit suffixes when ordering fields. Explicit Center and Pad columns require placement_centers and placement_pad_one respectively.

### Inspect and revise a population · 2026-12-21

[R13](retro-13-outputs.md) · [Variant Management](https://www.altium.com/documentation/altium-designer/variant-management-dialog) · [Design views](https://www.altium.com/documentation/altium-designer/variants-in-design)

From an idle design or Output Job editor press **C** then **V** within two seconds. In Projects, double-click a variant or right-click **Set as current**. Single click also activates it in Copperfold. Right-click a designator in Variant Management for fitting, reset, selection for comment editing and **Cross Probe**. Double-click the designator to locate the source. The current editor population and output choices remain independent.

Identity forms commit on **Save Variant** or confirmed deletion. Cancel discards the form. Fitting, comment, reset and paste-policy commands take effect immediately in project history. Closing the manager keeps committed changes. Ctrl+S with the manager open saves the project manifest. Job report settings apply on **OK** and are persisted with the Output Job. Cancel discards the draft. Direct reports start from the inspection population and a local choice only affects that report.

A variation whose physical source disappeared blocks dependent reports until the missing row is reset or the source restored. An unlinked row retains its population reference until removed or reassigned. The manifest preserves the requested population on a Gerber row even when the applied population is base because the stencil is disabled or no paste layer was selected.

The consolidated CSV preserves ordinary variant names. If a name conflicts with an emitted metadata column or would trigger spreadsheet formula protection, the quantity header gains a `Variant · ` prefix. Repeat the prefix until the label is distinct from all original names and other headers, ignoring case. The stored variant name, quantity order and reporting identity remain unchanged.

## Placement eligibility and coordinates

[M8Q Q3, Q5 and Q7](013-m08q.md) · 2026-12-25. An imported PCB occurrence supplies its own initial DNP, BOM and position-file eligibility. An absent exclusion means included, even if the linked symbol disagrees. A first transfer to a new board uses schematic choices. Change **Exclude from position files** in component properties and review the ECO. Only edited choices transfer. Toggle assembly reconciliation to propose all three values together. A discrepancy alone proposes no change. An explicit population choice overrides fitting alone. Neither refitting nor including No BOM rows bypasses position exclusion. Exclusion leaves artwork and stencil eligibility intact. Setup shows suppression separately from the row preview. This property substitutes for per-component output filtering.

Placement reference choices are independent snapshots in each report. Subtract selected X and Y from Ref, Center and Pad 1 independently, then apply optional bottom-side Y reversal to Ref and Pad 1 only. Locate uses original board coordinates. The sole physical pad on supported pinless hardware can supply Pad 1 without adding a schematic pin. The editor origin and any KiCad grid origin remain independent.

### Repeated channels and shared options

[Accepted M5 contract and public references](016-m05.md) · [Storage decision](../adr/0198-physical-assembly-variants.md) · 2026-12-27

The current inspection variant is remembered locally by project UUID. With a named variant active, use the physical tabs beside **Editor**. The **Variant Active Bar** toggles selected parts as a set. With no selection it starts crosshair placement. Escape or right-click ends the gesture. Under **Part Actions**, Toggle and Choose Alternate Part address the component under the pointer. **Variants** uses the selection or that component. Double-click a manager designator to return to its physical tab.

Use **Groups → Add Group** and review the membership of a schematic document, physical sheet-symbol subtree or component class. **Add Option** creates an unchanged option. Select its header to edit the member cells. Use the header context menu for **Rename** (F2), **Make a copy** (Ctrl+D) and **Delete**. On **Variants** assign the option at the group folder. The blank **(Fitted)** assignment removes the subscription and preserves all other edits, including inherited Not Fitted states.

A split package belongs to every document and sheet-symbol subtree containing a gate. Each group counts the package once. Loading a legacy project captures the original sheet-symbol path for stored source choices. Save the project manifest with the schematic if replacing a bound path. A later replacement with the same designator needs **Reset to Base** and a new choice.

Each property has one owner. Shared fields identify the group and option they inherit from. Direct reset controls apply only to direct changes. A direct Comment and a shared Finish can coexist. Two writers of Finish conflict, even if the values match. Reset the direct field or remove the subscription before retrying. A copied variant keeps subscriptions. Copy the option and assign the copy to diverge. A membership change blocks affected outputs until the original members return or subscribers detach and the group is recreated. Native manifests store option definitions, frozen physical paths and subscriptions separately from direct edits.

Expand **Parameter** to change a descriptive field or enter a new assembly parameter. Identity, model, sourcing and approval data stay protected. The variant report writes escaped HTML and `variant-occurrences.json` with physical identity, effective parameters and purchase details. Grouped purchase rows omit assembly metadata. These local commands and report formats are Copperfold choices.
