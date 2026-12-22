# T06 · Rehearse a board revision

2026-12-22 · [Contract](../specs/retro-t06-readiness.md) · [Plan](../plans/retro-0.3.0.md). Linux X11, disposable Power IO and synthetic two-channel diode board. No private design, live Altium session or real remote. Baseline 4fd1843.

## Design review

Returned a3f98783. D1 blocking, exercise successful and failed package creation. D2–4 major, verify the actual route, restore and undo, vary a model and swap pins, check severity and navigation. D5 minor, separate the fixed angle precedence from Auto and individually drawn conductors (DC-153). Independent recheck approved 04b79e39.

## A · Terminal copper

KiCad CLI 10.0.6 refilled synthetic zones during export. Compared Gerbonara and Shapely film samples at 1° intervals on a 1.25 mm radius around each of two 2 mm round lands, gap 0.5 mm and conductors 0.3 mm. Translated coordinates and used the respective Gerber axes. Footprint angle 90°. Each value below is the first centerline modulo 90°. Four equal arms with 13 samples per arm. Imported to new directories, opened native files separately and exported.

| Face | Absolute pad | Offset | KiCad | Baseline | Corrected |
| --- | ---: | ---: | ---: | ---: | ---: |
| Top | 30 | 0 | 30 | 0 | 30 |
| Top | 0 | 30 | 30 | 30 | 30 |
| Top | 30 | default | 75 | 45 | 75 |
| Top | 0 | default | 45 | 45 | 45 |
| Bottom | 30 | 20 | 50 | 70 | 50 |

A narrow polygon approaching only D1 K along 30° gave one spoke on D1 and all four on D2. Independent film connectivity found two terminals together. Both alternative ways to express 30° worked. At 0° and 45° D1 had no arm, the independent reader found disconnected copper and DRC reported two groups. The unrestricted baseline could be electrically clean with the wrong geometry.

On b02d48d4 opened PCB → Tools → Polygon Pours → Polygon Manager, selected the top VCC row, changed Follow pad to fixed 45° and two conductors, Apply automatically repoured. Ctrl+S and export measured two arms at 45/225°. Ctrl+Z restored four starting at 75° and spaced by 90°. Ctrl+Y, save and fresh export retained the two fixed arms. Independent reviewer also exercised negative fractional angles, both faces and component precedence. No repair of information lost in historical imports. Re-import from retained source when necessary.

## B · Electrical and revision controls

- Set both repeated symbol K pins to electrical NC on connected VCC. Projects → Validate Project returned two ERC_NO_CONNECT_WIRED errors. Messages double-click on the first located the Right instance D2 pin K. Changed the level through attached MCP, validated to two warnings, reopened and verified both, restored inherit to two errors. Automated checks cover an explicitly excluded passive pin, lone wiring, recovery, pin pairs and driver combinations. PCB has online and batch switches and waivers, no adjustable severity for the clearance rules. Both kinds of short use error diagnostics.
- Reused the Power IO divider setup in two separate scoped runs. Inspected generated solver input. J3 pins 1/3/2 correspond to supply, IO_IN, and return through a 0 V sensor. Two resistors of 3k and 1k produced 1.25 V and 1 V at 5 V and 4 V within 1 mV. Swapping pins 1 and 2 produced 3.75 V and failed the original check. Source-only changes left PCB and schematic unmodified.
- First film check on the original routed fixture stopped on coincident plated holes. Route → Review Duplicate Vias → Remove Duplicates removed two matching GND vias on the copy. Committed and tagged clean6 at 0c4a480. X11 Release Project succeeded. Matched six source files to Git and all 11 output hashes. Reopening and regenerating changed only the DRC session ID. Independent film reader verified 40 terminals across seven nets. Six 0.3 mm and eleven 1 mm plated hits, no unplated holes. Verified all 17 placement references and coordinates against native positions within 0.000002 mm and 17 single-quantity BOM entries. The pre-cleanup export had 19 hits. No guarantee of drill manufacturability follows from clean default rules.
- Unrouted IO_IN using attached MCP. J3.3, U2.2 and TP4.1 formed three groups. Undid an incomplete corner, saved 9526c0d. Ctrl+W from J3.3 to TP4.1, completion feedback, Esc, save, commit c932a80. One added track in Show History. Two groups and U2.2 disconnected, no ERC or ECO changes. Tools → Design Rule Check → Run, double-clicked DRC_UNROUTED in Messages and located U2.2. Restoring the preceding revision returned three groups and Undo returned two. No unrelated changes. On 71f5789a repeated after reopening with the same counts and Release Project on partial6 failed with one check error and no pending ECO. Verified no package created.

## Independent implementation review

Returned b02d48d4. Blocking B1 exact tangency of a 100000-unit track against a 3:4 pour edge escaped contact checks after floating-point overlay. Major B2 changing the saved revision stamp during dirty checking blocked tagged release after restoring and undoing despite a clean project. Confirmed the latter in X11. Reopening previously cleared the mismatch. Both regressions failed before correction. Reviewer approved 71f5789a with 33 disposable checks plus 28 polygon, 19 VCS and 19 rule tests. Tilted contact reported, positive separation stayed clear, saved PCB stamp unchanged, clean tagged release succeeded after Undo, altered attachment still blocked.

Unverified alternates include independent Online DRC timing versus Batch for every configuration, every context menu, alternate polygon commands and native Windows/macOS. These exercises do not reproduce the original private board or certify hardware.

Grouped gates target/retro/t06A passed formatting, locked build and workspace tests (1,207 passed, 33 ignored), all-target Clippy denying warnings, desktop and MCP smoke, parity and Windows GNU compile. After a runner exit 143 during tests, resumed from workspace tests on unchanged inputs.
