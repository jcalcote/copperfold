# 0080. Keep presentation settings separate from design identities

Accepted 2026-12-20. Extends [0076](0076-drawing-publication.md) and [0079](0079-independent-drawings.md).

An author needs to change paper, title information, sheet order, inspection symbols and output packaging without changing the PCB. A manufacturing drawing can otherwise appear valid after an unrelated datum takes the name of a deleted feature.

* Save a sheet template as local formatting only. Loading copies settings into the drawing without a continuing filesystem dependency. Save default linear and angular measurement styles independently and copy them at placement.
* Bind an ordered datum reference to a same-sheet object ID and its displayed letters. Reject lost, ambiguous or renamed references at publication. Rebinding by letter is explicit. Duplicate referenced objects together and remap IDs.
* Keep printed paper and document routing on the job. An empty selection means every drawing in manifest order. Disabling the output on removal of the last explicit source avoids silently broadening the next generation. Direct printing uses a transient profile.
* Exchange planar DXF graphics separately from manufacturing views. Keep geometry editable. Reject unsupported entities atomically. DXF outlines carry no assertion of design connectivity or dimensional tolerance.

These decisions support [the drawing workflows](../specs/technical-documentation.md#sheet-templates-and-drawing-output-profiles). They leave managed template revision tracking, geometric inspection and full CAD exchange for separate work.
