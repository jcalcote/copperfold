# 0180 · Separate model custody, display and solid exchange

2026-12-25 · [M8P](../specs/013-m08p.md) · [Evidence](../verification/013-m08p.md)

KiCad boards can mix a closed mechanical component, a sheet assembly, a VRML scene and a missing reference on the same footprint. A local copy establishes which bytes we have. Successful display establishes a different fact. Only a validated solid can contribute to the existing solid transfer workflow.

Keep the supplied asset with the project and retain each occurrence's transform and visibility. Resolve references only within the approved import roots. Do not execute scripts, resolve network dependencies or substitute an unverified sibling file for the selected body. Include source format in geometry reuse decisions. Apply KiCad's VRML units only at the KiCad boundary.

Check closure and orientation per solid. Permit a bounded, disclosed surface preview where an inconsistent cone has a complete directed boundary with the required transverse curves. Do not synthesize missing topology. Disclose numerical pole collapses in tessellated scenes. Report incomplete or absent geometry separately from a complete display mesh. Preserve those distinctions through reopen, review, replacement and export. A user needing a solid for an excluded occurrence must supply a suitable model.
