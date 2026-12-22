# V09 · Scoped routing and manufacturing rules

2026-12-22 · [Contract](../specs/retro-v09-rules.md) · [Plan](../plans/retro-0.5.0.md) · Linux. Separate routed Power IO and KiCad Dual copies.

## Before correction

Stdio MCP on 7afc82b8. VIN12 + J1 + Top resolved Connector width and Power Class clearance, diameter and drill. Bottom resolved Power Class throughout. DRC attributed a copper gap to Power Class. Both 75 and 750 µm preferred widths succeeded despite inherited limits of 150 and 500. Activating a profile with a 550 µm minimum produced an inverted interval (216535 minimum, 196850 maximum native units). A 450 µm minimum drill also succeeded against a 400 maximum.

See [V08](retro-v08-stack.md) for the independent L1–2 drill split with a 0.15 mm microvia and a mechanical 0.30 mm hit. Neither result licenses a fabrication claim.

With a 350 µm drill floor the returned drill triplet began [137795, 118110, 157480]. A minimum 350 µm annular ring and 300 µm hole also succeeded despite requiring more than 900 µm land. Swapping rule priority selected the intended 292 µm instead of 250.

## Design gate

Independent public reference review returned 386e2543. R1 needed separate application paths and a deterministic priority sequence. R1/R3 blocked on ambiguous valid preference handling, paired lands and mixed span checks. R2 needed a class-only witness and separate direct object and report navigation. R4 blocked on unsupported binary rule scope, independent technology limits and an incomplete import oracle. Approved a8c9ef15d91198254596e83dfff1389d4876b446 after [binding amendments](../specs/retro-v09-rules.md). Adjacent work in DC-054, DC-221–222 and V12. No licensed comparison.

Pre-change X11 managed copy. Open PCB, Design → Constraint Manager → All Rules → Applicable Rules. VIN12 Top showed preferred 9.8425 mil from Connector and limits from Power Class. The saved profile minimum drill was 300 µm. A local class and managed document are both reachable.

## R4 preliminary comparison on 9432309

Imported seven disposable variants. Source hashes unchanged. Moved each source directory aside and checked identical reopened PCB and DRC, then generated output. Standard VCC passed. Removing the arc gave two antennae and one open. Top gap 120079 native, Bottom 106299. Gerbonara measured 50 chords of width 0.200 mm on the 2 mm arc. Flattening dark and clear regions in order produced 0.99985 mm pitch and 0.24990 mm strands on Top and inner 1. The interior of Barrier had no pour on Top and copper on inner 1.

An added 450/150 µm laser via under 400/100 minima on the same span as a 700/300 mechanical via under 500/200 minima unexpectedly triggered both DRC_MIN_HOLE_SIZE and DRC_ROUTING_VIA_STYLE. The latter attributed the 150 µm bore failure to a 100 µm laser limit. Retained separate adverse controls at laser land 460, laser drill 160, mechanical land 710 and mechanical drill 310. The uncorrected mixed case at V08 did not include distinct laser floors.

## First candidate 393b7ce1

- R1. Ran policy priority, disable, preferred clear, rename, membership, stale transaction, Undo/Redo, dangling class and save checks. Removing VIN12 from Power Class with Connector still active exposes the legacy VIN12 minimum of 500 µm, correctly refusing a 250 µm preference. Removed Connector before the successful membership test. A project saved by the prior reader with preference 75 returned ConflictingRules. Correcting to 250 through MCP persisted and reopened. The diagnostic used raw native debug arrays. Legacy, Managed and Rules variants here use disposable manifest workflow selections on identical saved Power IO geometry.
- Managed X11. PCB Design → Constraint Manager → Physical, Ctrl-click +5V and VIN12 and right-click Classes → Add Selected to Class → New Class. Named it Test and Ctrl+S. Attached read confirmed both exact UUIDs. Edited name to X then replaced policy from attached MCP. Save refused and kept X visible with a stale warning. Refresh → Cancel retained the draft, Refresh → Discard and PCB Save All succeeded. Two Rules copies switched menus on Design → Rules with no visible dialog. Returned R1.
- R2. Right-click +5V track → Applicable Unary Rules displayed 0.15/0.292/0.5 and Power Class. Binary to Bottom GND reported no shared layers. Same net reported exempt. To U2.1 and back via overlapping-object submenu, both showed 0.236398 vs 0.25 mm with Power Class first then second. Escape canceled a second pick. On class alone, Ctrl+W lower J1 started at 0.5, 3 and Shift+W exposed 0.15 minimum and 0.5 maximum. Tab paused Properties, Shift+R changed mode, 4 and Shift+V cycled via sizes. Rule Preferred preview 0.292 with via 0.65/0.3. Click, Enter, Escape and Save All. Attached and fresh reads found track 36 width 114961. Tools → Design Rule Check → Run Design Rule Check, Messages → clearance → Edit Rule opened Power Class. Adjusted test gap to 230 µm, applied. Previous report went stale. Rerun left just the intentional antenna. Saved and reopened with that limit.
- R3. Rejected inherited 75 and 750, width 550 floor, drill 450 floor, impossible ring, and opposing drill cells on different foils including inner-to-through coverage. Verified 350/350 floors and 400 drill with 250 ring at 900 land. Unrelated preferences retained. Read diagnostics were hard to interpret and a via conflict could appear under width. Returned for correction.
- R4. Linux X11 File → Import Wizard → Browse. The isolated KDE session showed a KIO tags worker error. Dismissing allowed normal path entry and selection. Used Back, Cancel, repeated typed path and checked the named Unsupported pair notice before import and after writing to a new destination. Finish added the project. No source hash changed. Moved source away, Rules mode, identical reopened PCB, DRC clean, same arc and hatch readings on independent output. Laser and mechanical controls gave the intended separate warnings. A 310 µm mechanical minimum conflicts with a 300 µm explicit default preference. For isolated physical drill testing the 310 case therefore uses a legal 350 µm preference and a 300 µm physical hole.

Independent implementation review returned 393b7ce1. DRC missed a free via and an undersized inner land. Free lines overlapped under the active profile and a free pad bypassed its drill limit. An incompatible rule on unassigned copper allowed drawing. Pair inspection disagreed with DRC for joined unassigned lines. A reordered draft risked redirecting Edit Rule to the wrong row. Recheck No Net on actual geometry without rejecting valid imports for hypothetical absent targets.

## Corrected candidate cc0741b7ee1fbe4e10a9dc568d812f60f565f87f

Independent retest passed the complete returned set, including both low drill and low land attributions and measurements. Unassigned scope is checked against actual free strokes and vias. A dormant conflict does not block unrelated named-net work. The first affected stroke or via fails atomically. Joined lines require no clearance at their intentional joint. The reviewer exercised six desktop tests covering both draft guards and the standalone dialog. Earlier focused engine run had 186 passes.

Repeated the stdio and KiCad suite on this build. Priority, stale, class and legacy repair controls passed, including reopened 250 and 292 µm preferences. Laser 450/150 passed its distinct limits. Each of the four independent adverse minima produced its corresponding finding without implicating the other process. The mechanical bore produced both profile and via-style findings. Separate drill files and arc and hatch measurements repeated. Both VCC layers returned 59055/157480/255906 native from Route envelope/Local/Route envelope. Local gap controlled Top at 120079 and Power gap controlled Bottom at 106299.

X11 Rules. Design → Rules now displayed PCB Rules and Constraints Editor. Edited 250 to 260, Switch to Document View, Properties → Switch to Dialog View retained 260. Apply, edit to 270 then Cancel left 260 via attached read. Saved and reopened at 260. Messages → Edit Profile opened Gap floor at 350 µm. No profile and OK restored clearance 250 and drill minimum 200 from 300. Three violations reduced to one. Edit Rule selected row 2 Power Class. Moving it up invalidated navigation. Cancel kept the applied ordering.

Managed X11. Messages → Edit Profile opened Fabrication in the document. Cleared profile, Ctrl+S, switched to PCB, reran, Edit Rule opened Power Class. Ctrl+W on J1 with Connector active now previewed 0.25 mm. Commit and attached read gave width 98425. Distinct from the 114961 class-only route. Both tests extend a connected pad to an intentional stub.

## Boundaries and acceptance

Engine coverage includes standard, reversed, review and through-only controls in physical and stack, free strokes, inner arcs, scoped spacing, connected edits, refusal and rollback. Alternate keyboard layouts, native Windows/macOS, exhaustive combinations of route modes with each transition and profile, and repeated physical hardware input are unverified. R01e remains the source workflow baseline. Pair inspection and a class shortcut do not cover arbitrary predicate and matrix editing. See DC-221 and DC-222.

v09A on cc0741b7 passed formatting, locked build, Clippy with warnings denied, 1,366 tests with 33 ignored, MCP and desktop smoke, parity and Windows GNU cross-check. Rule inventory initially rejected the new profile member. Documented it and linked both mixed-process fault cases, then reran the coverage check. All 86 paired controls, 67 identifiers and 139 reference entries accounted for.
