# 0133 · Preserve existing footprints when terminal marks change

Accepted 2026-12-22. [Array contract](../specs/retro-u08-arrays.md) · [Stored recipes](0034-generic-pad-arrays.md)

An array can start on the lower edge or enumerate contacts in a different order from electrical numbering. A mark above the first column can point to the wrong contact. The rectangular first site is a per-bank shape preference and cannot determine terminal identity.

For bodyless manual patterns use electrical 1, then A1, then the first populated electrical pad. Seek a clear outward path from that terminal. Report an unavailable mark rather than drawing one across another row. Preserve the existing identity where the generated artwork is identical. Give changed patterns a separate deterministic identity so existing boards, siblings and fabrication outputs remain unchanged on open. Reconfiguration of an older marked footprint requires fresh review and order selection before adopting the revised artwork. Apply to the board through ECO. Stock presets and explicit body artwork have their own conventions.
