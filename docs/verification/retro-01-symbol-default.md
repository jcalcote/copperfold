# R01d2f · Local symbol defaults

Baseline b73b371 · 2026-12-21 · [contract](../specs/retro-01-symbol-default.md) · PRJ-001 CMP-002 W01

## Design review

Independent r01d2f_design reviewing f0bb17e461cbcc14c72b9dec73c49934273ab982.

| Finding | Required response in 4fc6d87d |
| --- | --- |
| Major S2–4 precedence | One standalone library setting seeded at creation, explicit A/B exercise, project editor snapshots and legacy recovery. |
| Major S2/S5 hidden pin control | Prefer View with a second component gate. Verify overlapping pick and deselection without changing hidden nets. |
| Major S1–2/S5 standalone scope | Two real pins and reopening. Menu, context, toolbar and P P. Pin editor and orientation follow-up R04. Separate project placement and transfer. |
| Major S4–5 view edits and wizard | Bind both choices on creation. Protect electrical revision and ensure template metadata never crosses. |
| Minor S2–3 grid and registration | Explicit custom, disabled and reverse cycle policy, visibility in Templates without Set as Default. |

Architect confirmed the two conflicting menu references and the additional Show All Pins gate against the dated symbol and placed component chapters in the contract.
Independent design recheck approved 4fc6d87d15404c4f3d7eeda39ccfb6fa194729f6. All five design findings fixed in contract.

## Architect exercises · Linux X11 via Xvfb

S1–2. File → New → Library → Schematic Library → Create. First blank, P P and two left clicks followed by Escape gave numbered pins at ±200 mil. Document Options made the canvas collapse after Apply on the initial implementation. Fixed viewport and repeated with the 50 mil default, 100 mil visible grid, metric and imperial switches, zero (Apply blocked), 50, Apply, G then Shift+G. Full canvas preserved. Double-click ID, WirePins, Enter. Add Latch, G, return to WirePins and confirm 100 mil for both. Save As, decoded points ±250 mil in the second exercise, unchanged by grid or unit changes.

S2–3. Startup Defaults → Add → From File → Symbol reviewed standalone Pilot. Confirmed light cyan paper, 50 mil snap, 100 mil visible, hidden inspection enabled and existing separate Footprint entry. Restarted. New library inherited options and zero pins. Open Schematic Library on an off-grid overlapping hidden VCC and visible passive pin at native (−1234567,300001). Show All Pins, select hidden row, toggle View → Show Hidden Pins off. Only visible terminal moved under drag. Original implementation overprinted both labels and Ctrl+Z failed. Repeated with distinct stacked labels. Ctrl+Z restored the exact off-grid point, Ctrl+Y repeated the visible drag, Ctrl+Z restored it again. Save As and independent comparison matched original pin IDs, positions, hidden assignments, names, library settings and symbol IDs.

S4–5. Project File → New → Component, ThermalProbe, switched to PCB Footprint, L, returned to Symbol, saved to project and Save All. Reopened with both the blue copper and cyan paper snapshots. Using shared engine on the copy, placed U71 at 135,130 mm and U72 at 160,130 mm. Wired 140.08 to 154.92 mm on their common Y. Verified the compiled two-pin net, executed ECO, saved and reopened, compared PCB and all 11 nets and found empty follow-up ECO. Independently decoded and re-encoded the four distinct symbol libraries from 65 paths under fixtures across tags 0.1.0 through 0.10.0.

## Implementation review

Independent r01d2f_review on 5bd98be6e9335b11d833865cc816be6aaa1ebc46. Locked build, six symbol and six authoring tests and two additional probes. Verified 100/50 mil placement, hidden selection, conflict and project protection. Confirmed overlapping text by egui exercise. Major S3/S4 by inspection, reproduced on desktop by architect. After both selected files were moved aside, the initial warning named only Symbol while accepting built-ins replaced both choices.

Both findings corrected and independently retested by r01d2f_review on 9365534e61c3db7308e1386b86dfdd909bf807fc. Three scratch probes and 12 focused checks. Confirmed dual input warnings and re-consent on both wizard and project creation, separate labels, hit priority, cleared selection and unchanged files. Architect also moved both sources after applying defaults. File → New → Component named both missing files. Restored only Symbol before accepting. Warning changed to Footprint only. Subsequent fallback retained the 50 mil and cyan paper settings. Both sources restored intact.

The initial workspace run reused a test executable containing review-only probes through a shared Cargo cache. Excluded that result from acceptance and checked for the real history and consent regressions on rebuild.
Linux pinned fmt, locked workspace build and tests (814 passed, 20 ignored), all-target Clippy with warnings denied, desktop and MCP smoke, parity and Windows GNU compile check passed. Live Altium, all context variants, native Windows/macOS interactions and full pin editing remain unverified.

Separate work tracked under [DC-015](../plans/deferred-capabilities.md) covers full symbol and pin authoring.
