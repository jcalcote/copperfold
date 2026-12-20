# 0084. Keep local bore spacing separate from drill and mask geometry

2026-12-20 · [C2](../specs/cm5-c2.md) · [Electrical clearance](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/electrical)

Store optional copper clearance on the library hole. Compute the effective minimum from the larger of this value and the active drill-to-copper rule. Apply that floor on all physical copper foils. Retain the actual diameter for drill programs, edge and hole spacing. A larger mask opening does not imply a larger drill or an electrical clearance rule.

An explicit zero in a KiCad 9 pad overrides its footprint default. Earlier zeroes inherit. Report conservative inheritance where a missing version makes this ambiguous. Warn on import that native rules can require more clearance. Keep legacy native holes readable without an override.
