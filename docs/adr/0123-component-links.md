# 0123 · Separate explicit PCB unlinking from a missing schematic source

2026-12-21 · [R09](../specs/retro-09-eco.md) · [Altium component links and net matching](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized), reviewed 2026-12-21.

A deleted schematic package leaves its old source identity on the PCB until the designer reviews removal. Deliberately unlinking a package in Component Links has a different meaning. It reserves the unmatched footprint and its pads for relinking. Record the PCB component’s own ID in its source field in this case. Physical schematic package IDs and PCB component IDs must be disjoint. Refuse ambiguous or duplicate links. This convention preserves the native record layout and existing non-null source field. Older versions may offer removal of explicitly unlinked parts. Review those changes before executing an ECO in an older application.

Perform Update writes only the PCB links in one revision-checked transaction. A later ECO separately reviews designators, footprints and net membership. Explicitly unlinked pads stay on their nets. A regrouping that would require deciding where to put those pads must wait for a link. Never use a matching designator alone to rewrite a saved source ID.

KiCad conversion already uses the schematic ECO to create electrical packages. It retains supported independent holes and graphics as board objects and rejects unlinked electrical footprints. It does not assign the new marker to an imported package.
