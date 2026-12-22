# R12 · PCB verification and testpoints

2026-12-21 · [Contract and dated references](../specs/retro-12-checks.md) · 4d16b73

## Independent design review

Changes required on 9a8426c7. Approved 17f3e139 after the following findings. All 50 entries in the tagged probe ledger have workflow owners.

- B1 blocking. Preserve stage identity even with shared diagnostic IDs. Separate partial runs from complete verification.
- B2 blocking. Invalid assignments cannot silently count or pass as usable sites. Distinguish explicit zero, cleared inheritance and optional sites.
- D1 major. Ordered tutorial, scoped mask repair and generated report cleanup.
- D2 major. Inspection actions, navigation and cross-panel context.
- D3 major. Pin 17 original batch checks and engine keepout. Cover fault repair, Hole Size Editor and Messages from schematic.
- D4 major. Selective assignment and search priority, stage summaries, access, filtering and aliases.
- D5 major. Rule boundaries, authoring modes, transfer and recovery.

[DC-095–100](../plans/deferred-capabilities.md) retain separate fixture, routing, exchange, diagnostics and waiver goals.

## Baseline

Real stdio MCP on a disposable tagged Power IO copy exercised all seven R12 entries. Toggled J2-1 access on and off, assigned a fabrication contact and populated top fabrication and bottom assembly. Setting 1 mm fabrication spacing and +5V usage count two produced two constraint changes. ECO applied both and DRC returned one DRC_TESTPOINT_USAGE finding. Assigning +5V again restored clean DRC at revision 9. Reports contained eight fabrication sites and six assembly sites, each with a combined fourteen-row coverage table. Checked stale replays and missing revisions on the mutations.

### Prohibited-site control

After assignment, explicitly forbade +5V sites in both stages and executed both ECO rows. Saved and reopened using the CLI. Baseline diagnostic report listed two prohibited fabrication assignments on J2-1 and J3-1 and one prohibited assembly assignment on J2-1. The manifest correctly marked validation_failed but both contact CSVs still contained the three prohibited entries with reason strings. Confirmed legacy DRC_TESTPOINT_ACCESS three times without machine-readable stage. A separate clean copy passed.

## Candidate fa8ac02a · Linux X11

- Re-exported both baseline snapshots through current CLI. Clean fabrication and assembly contact CSVs byte-identical to 4d16b73. Prohibited case yields six fabrication and five assembly rows, all Exposed, no +5V. Fourteen coverage rows retain two and one illegal assignments and validation_failed.
- Tools → Design Rule Check, Create Report File on, Create Violations off, limit one. Generated .edadrc tab labeled Partial DRC with one finding, two truncated. Link jumped to J3-1, Messages reported the partial check. Testpoint Manager showed two illegal fabrication and one illegal assembly. Clearing J2-1 on Top reduced only fabrication to one. Ctrl+Z restored the assignment and marked earlier report stale.
- File → Assembly Outputs → Test Point Report. Filter j2, mil, Copy Displayed CSV. Isolated X11 clipboard contained only header and J2-1 Bottom at 1811.023600,905.511800 mil, including the prohibition reason. J2-1 link activated Bottom at the corresponding physical pad.
- PCB panel → Hole Size Editor. Eleven 1 mm plated pad holes and eight 0.30 mm vias. Located (14,14.5), Edit Group Drill → 0.25 mm → Apply to Group. Attached JSON showed all eight lands at 236220 native units and drills 98425. Only vias and revision changed. Ctrl+Z restored everything except revision.
- A1. +5V showed zero assigned despite two flagged top contacts. Counts were of valid sites only. Optional uncovered LED_A was included in the incomplete summary with no indication of optional status.

### Independent implementation findings

- IR1 blocking. An external style change produced a stale warning, then saving Usage refreshed both baselines. The unchanged draft could subsequently overwrite the newer style.
- IR2 major. Remove From Project did not open its prompt until the PCB was active.
- IR3 major. J2-1 Fabrication Usage Edit Rule opened All nets instead of the offending +5V override.
- IR4 major. Waiving J3-1 after report generation altered displayed waiver information in the old tab.
- IR5 minor. Reviewer confirmed A1 assignment count.
- Reviewer verified stage filtering, disabled stale links, refusal after symlink substitution, scoped clear and undo, filtering reset, direct report settings and prohibited contact exclusion.

### Probe release control

On the clean assigned project added a 3.2 mm nonplated bore and enabled drill drawing faces, guide, coordinates and IPC netlist. CLI generation and scripts/verify_drill_release.py readback found 43 electrical records, 20 NC hits, both drawing faces, guide, 8 fabrication and 6 assembly contacts and 14 coverage rows. Opened the saved job in the Linux desktop, pressed F9 and verified the release-managed revision-0-1 directory with scripts/verify_output_adapters.py in the same session. All 18 outputs matched bytewise between desktop, CLI and stdio MCP, with matching manifests after container normalization.

## Retest · fb35bb64

I repeated both clean and prohibited exports. Counts and clean contact bytes matched the previous control. Repeated full DRC on the prohibited copy. Three findings. Opened Remove From Project on the active generated report, canceled, reopened and chose Remove · Keep File. Returned to PCB with the report file still present. Manager now showed two assigned, zero valid, two illegal for +5V fabrication and separately identified one optional uncovered assembly net.

Reviewer independently closed IR1–5. Stale style or usage blocked both writes and transfer. Reload retained the external change through subsequent editing. Active report removal, cancellation, keep, refusal after symlink replacement and deletion of the restored original succeeded. Shift+V at J2-1 opened the actual +5V usage override. Old revision zero stayed unwaived and the new revision four matched its own J3-1 waiver. Manager agreed with actual checked flags.

Not exercised end to end here: full clearance and mask tutorial, all online and panel alternatives, cross-project changes, every filter alias, native file dialog, every OutJob origin combination and non-Linux desktops. Carry to R15. Testpoint assignment and report state are native project metadata. No new board geometry was introduced. The drill change reuses R10–11 construction controls. Physical probe access and KiCad equivalence of testpoint policy remain unverified.

Grouped gates on Linux for fb35bb64 passed. Formatting, locked workspace build, all-target Clippy with warnings denied, 1,124 tests passed and 20 ignored, MCP and desktop smoke checks, parity validation and Windows GNU compile check. Logs in target/retro/checksA.
