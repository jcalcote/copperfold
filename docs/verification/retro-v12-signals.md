# V12 · Differential intent and timing

2026-12-22 · Linux · [Contract](../specs/retro-v12-signals.md) · [Plan](../plans/retro-0.5.0.md).

Pre-change signals_reference example. Independent verify_signals checks passed for lane pitches, layer transitions, plated holes and pin entry. verify_timing against the already built example and desktop reported +2 mm and +12 ps per lane. Gerbonara measured 3.9996 mm of additional copper across the pair.

## Before changes · 1b989b9

Via stdio MCP, USB at offset 0, 1.5 and 3 mm had lane lengths 40.57990, 41.82254 and 43.06518 mm respectively. Coupled lengths 37.50000, 37.74853 and 38.99117. Minimum edge gap 0.35000 throughout. Two tracks, no vias, clean each time. The timing and original pair examples use different offsets. On quad, USB0 alone to inner 1 left two opens. Both pairs produced eight tracks, four vias and clean DRC. The eight-lane bus with 0.55 gap gave eight tracks and no vias, clean. Reusing the pre-edit revision failed in each case.

Disposable Dual with default differential width 0.24, gap 0.35 mm and one route as a generated tuning_pattern member. CLI reported the retained track, loss of parameters and handles, and need for pair review. Moved source aside and reopened. Recorded 240/350 µm rule, two original tracks and one via. No fabricated pair assignment.

Repeated on the Supplies class at 265/338 µm with VCC 10–30 mm and two-via limit and a second compound condition. Reopened one VCC path with 10000/30000 µm and max_vias 2. The import report identified the compound expression for manual transfer. The measured net has an arc and required manual review.

## Design gate

Returned 575a4d6a. Approved d320f21c after separating offsets, documenting substitutions, distinguishing planar and full path measures, tightening unavailable timing and target decisions, and restoring tagged import, recovery and control cases. See DC-232–235.

## Additional reference controls

- USB with existing routing at +1.5 mm. An unauthorized replacement attempt without the replace flag refused with the prior revision and PCB intact. Explicit replacement to inner 1 with +2 mm transverse offset, Undo, Redo, save, reopen matched across all PCB fields. Gerbonara located both drilled transitions (25, 16.6) and (25, 17.4) mm on both foils. Long runs had width 0.25, center pitch 0.60 and edge gap 0.35 mm. Six drill sites in total. This is a perpendicular via bank.
- 400 ps budget with no propagation rate withheld delay and produced DRC_HIGH_SPEED. With 6000 fs/mm measured 250.9352 ps on both members. Paired two-lobe tune added 2 mm on each to 43.8225 mm and 262.9352 ps. Reopened and attempted a single-lane addition. Inward expansion blocked. Reversed outward to 45.8225 mm and 274.9352 ps. Both members now flagged group mismatch. Undo restored the clean 43.8225 mm pair.

## Desktop and independent checks

Linux X11 on disposable signals_reference copies. Attached MCP read only while the desktop owned the session. Reopened from disk over a new stdio session. Candidate ebc8bd66.

- H1. Selected USB wire, Place → Directives → Differential Pair, edited USB0 to USB0a. Design → Update PCB Document showed one checked update row. Validate and Execute opened PCB. Revision 2, existing pair class USB, zero traces and two opens.
- H2. Route → Interactive Differential Pair Routing, Pick on PCB from J2 lower pad. Tried 3, Shift+6, 4, Shift+Space, 5/6/8, Shift+R and Tab. Settings retained the bank and showed Walk Around, maximum via size and −3000 µm. Resumed, keypad *, Backspace and Space. Green mirrored preview at +3000, fixed miter and aligned-bank feedback. Escape left revision 2 untouched. Repeated from J1 upper pad, click committed two tracks and clean DRC at revision 3.
- H3. On eight unconnected nets Route → Interactive Multi-Routing → All. B, Shift+B, C, Tab, resume, −1500 µm offset and click. Attached readback at revision 1 found eight tracks, no vias and clean DRC. Ctrl+Z returned all eight opens. Ctrl+drag around J1 pads selected eight. Held Active Bar routing icon and chose Interactive Multi-Routing. All eight already checked. Reverse on D4 blocked the bank as too short. Escape retained revision 2.
- H4. Ctrl+drag selected two USB pads through overlaid tracks. Right-click → Create xSignal from Selected Pins… gave J1-A1 to J2-A1. Reverse twice and Apply. Revision 4, Path 1 at 43.065179 mm, unknown delay, no issues. Saved and reopened with the same value.
- H5. Right-click upper run → Interactive Diff Pair Length Tuning. Preview on PCB, Shift+G twice, comma, period, 3, 4, Space, 1 and 2. Two lobes, 1500 µm flats, 2000 µm extra, gauge 45.065 mm and zero skew. Right-click and Escape, then repeated and clicked to commit. Revision 1 measured 45.065180. Ctrl+Z restored 43.065179 and Ctrl+Y restored 45.065180. Save and reopen matched, clean DRC and new history. Manual gauge target wording reviewed separately below.

## Review and corrections

Design returned 575a4d6a and approved d320f21c on 1b989b9. Implementation review returned ebc8bd66 for an ambiguous pad on both nets, solo automatic tuning breaking group and separate differential skew, premature green swap targets and an optimistic manual gauge. Independent probes on 6025906d confirmed these corrections. They also exposed 2.001 ps projected delay mismatch against a 1 ps limit for equal lengths with 6000 and 7000 fs/mm profiles. Returned H5 again.

Linux X11 quad on 6025906d. Tools → Pin/Part Swapping → Interactive Differential-Pair Swapping, picked J1 A1 then C1. Both mates highlighted. Review showed A1/B1 and C1/D1 in P/N order. Apply disabled until acknowledgement. One edit, four unrouted nets. Saved and reopened, J1 now USB1 P/N then USB0 P/N, J2 still USB0 P/N then USB1 P/N. Zero forward ECO rows. Yellow picking hint hard to read against light workspace, returned with H5.

Reran controls and independent scripts verify_signals and verify_timing on the first correction. USB, inner-layer quad, bus, timing and replacement measurements matched the baseline. Independent Gerber and drill checks passed.

Signal correction 5a287227 passed independent recheck on both pickup lanes. The +2001 µm proposal fails at 1 ps and passes at 3 ps. Reviewer ran 18 signal tests, 11 timing tests and 16 scratch controls. Repeated the stdio, import, plane transition, drill and timing controls on the workspace build.

**DC-088.** Final desktop with two completed USB paths, Outer profile 6000 fs/mm, group skew 10 µm. Swap on the timed, routed J1 pair gave a readable black-backed refusal. Escape, Route → Interactive Diff Pair Length Tuning, upper run, Tab. Automatic unavailable for already matched paths. Preview explicitly labeled manual target. Both paths went from 41.823 mm and 250.935 ps to displayed 43.823 mm and 262.935 ps, zero skew. Applied, checked attached readback, accepted save in close confirmation and reopened with a fresh session. Both measured 43.822539 mm, 262.935237 ps and clean DRC. The earlier replacement control exercises layer reroute separately.

**Limits.** The tests do not establish interaction equivalence with Altium. No fresh visual check of non-default suffix discovery, repeated-channel placement, PCB panel deletion, Ctrl+Shift+wheel, settings before pickup, context swap, all single-ended settings or profile edits. See the prior tagged rows for earlier observations. Independent engine tests cover swap eligibility, competing identities, skew limits and retained assignment protection. DC-086 remains open for obstacle phase and transition patterns. DC-232–235 track adjacent work.

KiCad Dual on a disposable copy also contained a generated tuning pattern referencing one segment. Imported as ordinary routed copper with explicit loss of handles and parameters. Moved source away. Two straight members, one via, no invented pair, 265/338 µm class, one VCC timing path with 10–30 mm and two-via cap. Arc blocked measurement, DRC_HIGH_SPEED.

## Batch regression

v12A passed formatting, build and lint. The full workspace caught one failing test, automatic_length_match_and_impedance. The first lane would temporarily violate group skew during construction. Correction c5567c74 stages lanes privately and checks group reports before returning proposals. All 51 focused tests passed including the original two 42 mm paths and a conflicting 41 mm ceiling with a 10 µm skew limit.

Independent c5567c74 review passed 22 batch tests, 11 timing tests and 17 scratch controls. Both path orders and both routing strategies produced clean matched routes. Invalid length, delay and unknown-rate combinations returned no proposals and replay refused all twelve. Failed measurements remained in path order.

v12B on c5567c74 passed pinned fmt, locked workspace build, all-target Clippy with warnings denied, 1394 tests with 33 ignored, desktop and MCP smoke, parity generation (142 workflows), Windows GNU compile and 86 fault/control pairs. Repeated the stdio, KiCad and CAM checks on that build. No native Windows or macOS execution.
