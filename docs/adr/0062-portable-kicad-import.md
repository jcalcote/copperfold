# 0062 · Preserve design intent during project import

Accepted 2026-12-17

[Altium microvia documentation](https://www.altium.com/documentation/altium-designer/pcb/blind-buried-micro-vias) specifies laser output per layer pair. A span alone cannot distinguish two processes. Mixed spans store an explicit drill process on each via (Vias/Data field 14), with mechanical as the new-via default. Existing vias without overrides inherit their stack definition. Laser drilling requires adjacent layers. Route diameter and drill rules may target either process. Recheck fabrication profile limits separately.

[Altium KiCad import](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/kicad-import) preserves project relationships. Use project-owned native data for supported assets. Preserve source discrepancies, and retain non-equivalent exclusions for review without suppressing unrelated native diagnostics. Keep private regression inputs outside the repository.
