# R01d2e · Local footprint defaults

Baseline 0e16031 · 2026-12-21 · [contract](../specs/retro-01-footprint-default.md) · PRJ-001 CMP-002 CMP-009 W01

## Design review

Independent r01d2e_design reviewing 516b3480f063dfdc20c2e32361c72e43e372ac05.

| Finding | Amendment in 24d71e37 |
| --- | --- |
| Major F3/F4 mixed profiles | Store an explicit library profile. Verify A and B with contrary Assembly appearance and promotion independent of active footprint. |
| Major F4/F5 missing Tools wizard paths and destination | Main and context Tools, panel, first blank, project handoff and exclusions with explicit recovery. Record limits of the metric wizard at R04. |
| Major F2/F4 incomplete layer inventory and collisions | Enumerate singles, pairs, common rows, double-click, deletion and inactive references. Test distinct Dimensions classes, half-collision and number changes. |
| Minor F1/F3 KB evidence | The introduction covers both workflows in both storage modes. |

Architect confirmed the KB introduction and local screenshots, footprint wizard launch routes, and mechanical layer tables. See dated links in contract.
Independent design recheck approved 24d71e3750d2dfd9c4dabf3c083400e75e7c8f02. All four design findings fixed in the revision.

## Integrated exercises · Linux X11, Xvfb, isolated user directory

- F1/F2. File → New → Library → PCB Library → Create started with PCBCOMPONENT_1. L, layer row context Add Component Layer Pair, Assembly at 41/42 with custom names. Save As Studio.edapcblib. Independently decoded settings and zero pads. First pass exposed clipped tools at 1280 × 800 and missing eye glyphs. Implementer split the toolbar, painted visibility icons, exposed newly opened layer edits and applied type names. Verified fitting controls, visibility icons and actual appearance with settings on restart.
- F3/F4. Used a separate library made from ten routed Power IO footprints. Library default and first footprint have visible Assembly, blue top copper #0C58F4, Assembly pair 41/42 and inspection Dimensions at 34. Nine others have red top copper and hidden Assembly. Preferences from editor → Templates → Set as Default, reviewed actual colors, sides and numbers. Confirmed. Tools → New Blank Footprint and Ctrl+S. Studio retained its original settings alongside the new, empty blue footprint. Desktop restart with default, new library. Named Probe, manually placed two through pads and drew Assembly rectangle. Hid top Assembly then Tools → Footprint Wizard → BGA → Finish. Saved and independently decoded exactly Probe and BGA with two and 36 pads and new IDs. Both use blue. Probe kept hidden Assembly, BGA visible. Reopened through File → Open PCB Library, used L, made the blue rectangle visible again and discarded the unsaved change. Source template and project hashes unchanged.
- F5. Project Tools → Footprint Wizard → BGA → Open in Component Editor, PCB Footprint, L, Save to Project, Save All. Only project footprint and symbol files changed. File → New → Component also showed the profile. Reopened BGA in the shared engine. Added U45, applied ECO, moved to 36,10 mm on each face at 90°. Saved separate projects, reopened each, checked PCB and footprints identical to their saved state, 36 pads and empty follow-up ECO. Power IO regression compares generated file hashes across hidden-layer round trip. Display settings do not define new board geometry or change import semantics.
- F1 recovery. On a disposable v0.1.0 archive copy opened footprints.edapcblib from the active project in the standalone editor and renamed a footprint. Ctrl+S refused in-place save with Save As guidance. All six project files byte-identical. Saving outside the project worked. Replacing the external file during editing blocked the next save, though its initial explanation mentioned a template limit.

## Implementation review

Independent r01d2e_review, initial diff 5d675933e618b6548d0bc5b8e99adfccca20faf0. Exercised blank, L, visibility, Add, wizard Finish, Keep Editing and Discard in a separate Xvfb session. Project bytes unchanged. Typed remapping, pair/single collision rejection and stale revision controls passed.

- Blocking F1/F3. An unfamiliar field inside footprint details survived template review and disappeared in a standalone rewrite.
- Major F2/F4. Deleting a PGA land with a 1050 µm slot orphaned the plated slot through save and reopen.
- Major F5. After placement and ECO, a combined rename and visibility change was mistaken for a physical revision.

All three fixed. r01d2e_review approved revised implementation diff 6721783dad517145516bb60500c5b4e08569a10b. Independent retests rejected unknown nested data and orphaned slots, retained valid slotted PGA and legacy controls, allowed combined rename plus view edit and still rejected real pad movement. Linked pad removal guard inspected. Architect retested replacement with a larger file on Linux. Reopen or Save As guidance appeared and replacement bytes survived. Repeated the project ECO and flip checks. Startup Preferences → Defaults → Add → From File → Footprint → Studio showed its designated first profile even though the second footprint had another. Canceled preview. Decoded all five distinct .edapcblib fixture files across 65 paths in tags v0.1.0 through v0.10.0. No claim for untested external libraries.

Linux fmt, locked build, workspace tests (806 passed, 20 ignored), locked all-target Clippy with warnings denied, desktop and MCP smoke, parity and Windows GNU compile check passed. Native Windows, macOS, live Altium, every picker/context permutation and all individual layer roles were not exercised. Further wizard pages, layer artwork and full transfer are R04 follow-up.

Separate work tracked under [DC-016 and DC-017](../plans/deferred-capabilities.md) covers footprint editing and additional package wizard coverage.
