# 0114 · Reconstruct earlier saves and identify salvage separately

Accepted 2026-12-21 · [Recovery C](../specs/retro-02-recovery.md)

A project can span several saved files. A valid single document does not prove the collection was saved together. Compare the journal with actual member identities, versions and bytes. New journals bind the target manifest and ordered entries for consistency. The checksum cannot authenticate the writer. Older journals cannot establish that all entries survived.

Keep a recovered copy in its own directory. Preserve project and member IDs so the design retains its references. Preserve the original group link and files. Include recorded inputs needed to use the project offline. Disclose current ancillary copies separately from bytes confirmed by a prior hash. A candidate chosen without sufficient journal evidence is a salvage operation. Require the designer to choose which candidate to use.

[Altium PCB recovery guidance](https://www.altium.com/documentation/knowledge-base/altium-designer/file-type-not-recognised-when-opening-a-pcb-document) reviewed 2026-12-21 supplies the source sequence. Local journal evidence, isolated publication and the CLI are Copperfold decisions.
