# 0171 · Separate source protection settings, mask films and via processes

Accepted 2026-12-25 · [M8L](../specs/013-m08l.md)

Imported via overrides may match the board today and still have different intent after a board default changes. Preserve provenance by face. Allow a selected group to return just one face to its board default. Preserve pad tenting metadata independently of mask film membership because the KiCad 10.0.6 pad controls plot openings even with this flag set.

[Altium via properties](https://www.altium.com/documentation/altium-designer/pcb/pads-vias) separate mask tenting and IPC-4761 via types. Copperfold cannot infer a particular standardized type or material from the source booleans. It carries covering, plugging, filling and capping as process requirements in a companion schedule. Through-process records apply to the actual drill span. Only external faces the span reaches can get side-specific instructions. Record an explicit request on an inaccessible side for review without instructing the fabricator to apply it.

A fabrication handoff must include the schedule and resolve any ambiguous subassembly processing directly with the fabricator. Independent process layer generation and type authoring remain [DC-448](../plans/deferred-capabilities.md).
