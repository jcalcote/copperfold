# Physical rules for PCB routing

Implemented subset for 0.5.0, 2026-12-17. [Decision](../adr/0047-routing-policy.md) · [Acceptance](workflow-matrix.md#w08-28)

## Working with the board

1. Choose **Design → Constraint Manager → Net Classes**. Add and name a class. Filter and check existing PCB nets. The same net can belong to several classes. Renaming a class updates its rule references. Release those references before removing the class.
2. Under **Physical Rules**, use **Add Rule**. Select a row by priority or name, then set its conditions and limits. All selected conditions must match. Component means any net on that component’s pads, across its entire route. Use the layer selector to narrow that scope. Empty selectors match all. Dimensions are whole micrometres. Check only the properties to override.
3. Use **Move Up**, **Move Down** and the enabled column. Row 1 has highest priority. The first matching enabled row wins independently for track width, via diameter, via drill and clearance. Each size triple is minimum, preferred and maximum. Example starting values are editable. A width rule can override an applied project or net width. Clearance can only tighten the underlying floor.
4. Optionally add and select a **Fabrication** profile. Enter the fabricator's minimum width, gap, drill and annular ring. **No profile** releases all four limits. **Review only** still applies dimensions and keeps lamination advisory. **Through only** excludes partial drills and laser types. **Standard** starts conventional cores on even physical layers and **Reversed** on odd layers. Both require even foil counts for partial mechanical spans and reject overlapping, non-nested subassemblies. Neither certifies laser processing. See [lamination](layer-stack.md#lamination-review).
5. Check **Applicable Rules** by net and layer before committing. It previews the draft in mm with the matching row for each property and the selected profile. A row may match while a stronger minimum controls the effective value. A via uses the first matching size row per property over the actual drilled span, including a through drill used in place of an undefined pair. For clearance, take the larger of the two nets' requirements on every common layer. Separate layers do not interact.
6. **Apply PCB Rules** changes the session in one undoable transaction. Save the PCB to persist. Closing discards unapplied board edits. Reload after a revision change. Invalid ranges, duplicate names or members and dangling references cannot be applied. If an ECO deletes a referenced ID, edit the class or rule before retrying. **Source Rules** retains the separate save and Update PCB workflow for inherited settings.
7. Route with minimum, preferred, maximum or user dimensions. Existing copper is never resized on Apply. Changes to a routed path can be blocked by width, via, spacing or construction limits. The clearance overlay, walkaround, push, slide, connected component drag and pour clipping use scoped spacing. Run **Tools → Design Rule Check** for existing copper. Select a violation in Messages to see its measurements where available. **Edit Rule** or **Edit Profile** opens the attributed override or profile page on a fresh report. Rerun checks after edits.

## Shared interface and limits

Read the PCB with `eda.document_get`. A missing `board.routing` means an empty policy. Send the entire policy with `eda.pcb_set_routing_policy` and `expected_revision`. Omitted lists are cleared. A minimal policy for a top-layer override follows.

```json
{"rules":[{"name":"Top signal","layer":"top_copper","width":[150,250,500],"clearance":250}]}
```

Optional `classes` entries hold a name and PCB net UUIDs in `nets`. Rule conditions are `class` by name, `net` and `component` by board UUID, and `layer` by stable key. Set `disabled` to suspend a row. The other size triples are `diameter` and `drill`. Each entry in `profiles` has a name, width, clearance, drill, ring and build (review, through_only, standard or reversed). Set `active` to a profile name or null. Query `eda.pcb_resolve_rules` with `net_id` and `layer`. The reply includes settings in native units, matching rule names and the profile in µm.

Public references reviewed 2026-12-17 include [Constraint Manager](https://www.altium.com/documentation/altium-designer/sch-pcb/constraint-manager), [scope and priority](https://www.altium.com/documentation/altium-designer/pcb/defining-scoping-managing-design-rules), [interactive routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) and [conventional core construction](https://www.eurocircuits.com/tips-tricks/blind-and-buried-vias/). The grouped tabs, restricted condition selectors, symmetric clearance floors and profile editor are Copperfold choices. Arbitrary Altium queries, object-pair clearance matrices, schematic class transfer, per-fabricator capability libraries and full spreadsheet interaction remain open. No live Altium comparison.
