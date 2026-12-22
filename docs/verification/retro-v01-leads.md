# V01 · Lead refit and pickup

2026-12-22 · [Contract and dated references](../specs/retro-v01-leads.md) · [Plan](../plans/retro-0.5.0.md) · e740124. Linux, isolated X11 and project-owned copies. Public references only.

## Design

Independent reviewer challenged 5a4d6ac6 against placement, preferences, wiring, shortcuts, bus entries, public static illustration and tagged tests. Four major omissions in the checks. L3 needed entry-to-pin identity through extensions and Redo on refusal, plus a grabbed elbow where the old location still touches a leg. L2 needed measurable lane pitch and order for the full sweep. L4 needed individual Drag pickup with Always Drag off, miss, cancel and subsequent pickup. Minor clarification on MCP decimal strings. Incorporated and independently approved 5441401373bb3b5d3dace03422a5873930667a2c. Exact geometry is project policy. Preference variants remain DC-182, entry editing V02. No live Altium or video observations.

## Baseline

- Power IO hierarchical, IO.edasch. Zoomed over IO_IN and dragged port and U2 repeatedly. Observed rejected preview on one return. Saved after seven accepted revisions. Separate stdio readback found two added runs and the edited port and U2 positions. Compared compiled component, pin ID and number sets per net, ignoring order and coordinates. All 35 pins in eight groups matched. BOM, ERC, DRC and PCB geometry matched, no ECO rows.
- Bus Demo. Four Page Ups, J2 down a pitch, trunk dropped halfway then level. Observed staggered leads and J2 straightening. Dragged D3 away from the caption, Undo, Redo, Esc, Ctrl+S. On fresh readback nine labels and nine bus records, four bent J1 leads and straight J2 runs with two D3 extensions. D3 caption could land close to the trunk caption. ERC clear.
- U05 stdio replay checked the segment coordinate schema, valid millimeter movement, bare string and stale revision rejection and exact Undo.
- Hierarchical Bus. Three Page Ups and four successive Receiver drags across alignment and back produced four revisions and restored the straight run. Both bus projects reopened with each named pair unchanged (eight pins across four nets), unchanged BOM, ERC, DRC and PCB geometry and empty ECO.

## Candidate 4f1980902528934836170f055d377df6255a35e0

Explicit pickup was limited to parts and power ports. The original subset guard allowed new taps and the fixed-end reshape path lacked a physical check. Redundant inline points could block refitting at an unjoined crossing. Multiple labels could target one occupied point. First batch included shared bus diagnostic comparison and four focused test groups (110 passed).

During the batch, with Always Drag off, Active Bar Drag accepted a missed click followed by D3 pickup and translated the caption and run with two extensions. Edit → Move → Drag moved J2 with all leads, Undo restored it. Both entries picked up IO_IN. Escape cancelled U2 preview. Reopened child retained eight named groups and 35 pins with unchanged downstream comparison. A near drop could visually obscure D1. At 0.5 mm grid, 5 mm and 5.08 mm separated the wires by 31,500 native units, so distinct pins and a legal drop were correct. On the built candidate G twice to 1.27 mm, Active Bar Drag D0 exactly four steps onto D1 showed red contacts and blocked feedback. After a valid upward translation and Undo, repeated the rejection. Ctrl+Y restored the valid move. Saved readback retained nine labels, ten runs with two extensions, exact four named pairs, clean ERC, matching downstream comparison and empty ECO. Real stdio moved a vertical segment to 3200 mil and horizontal to 124.46 mm. Bare string and stale retries rejected, Undo restored each.

## Implementation review

Independent challenge of 4f198090. 62 focused tests passed. Disposable fragmented IO_IN (five drops), U2 (two), Receiver (five), reopen, ERC/ECO and both drawing directions for elbow drag passed. Desktop paths inspected. Three L3 findings returned together.

1. Major. Move a port to the opposite level with a free label exactly at the seam (8,0) or (8,4). Four extra bends remained. A true endpoint is protected, an unbranched internal seam is transparent.
2. Major. Bus Demo J1 D1 translated right by 1,000,000 native gained a direct tap in addition to the diagonal. The pair of trunk and label IDs and ERC were unchanged. Preserve attachment kind and count.
3. Minor. Two labels on a collapsing leg at x=12 and vertical crossings at 6 and 18 could exhaust four projected points despite available legal positions.

Visual near-overlap diagnostics are a separate goal, DC-201. The electrical guard must continue to distinguish a near miss from a real contact.

## Retest

2cb2e708a60e8b8790210b4b0f3b23c6644130f3. Three regression tests failed before correction. Track free seams, distinguish direct contact counts from entry contacts, and bisect the available intervals through eight levels for alternative safe anchor positions. Independent reviewer passed all 65 focused tests and eight scratch checks. Both seams straightened. Two to six labels found distinct safe positions. Extra D1 direct tap rejected without mutation. Power IO reopen and repeated Receiver edits passed.

Architect replay on this debug build. J2 down, bus partway then level, saved and reopened, four straight right and four staggered left. Dragged beyond, back across alignment, undid a picked entry and adjusted trunk one grid step. Four straight left, staggered right, nine labels. Fresh comparison at each save retained the four exact named pin pairs, clean ERC and no ECO or board differences. Repeated stdio both axes, rejection and Undo. Other desktop key combinations rely on U03/U05 and focused tests. No claim of exhaustive pathfinding or automated caption clearance.

Acceptance v01A, same source hash. Pinned fmt, locked workspace build, all-target Clippy denying warnings, 1,295 tests passed and 33 ignored. 187-tool MCP smoke, desktop save and reopen and 129-workflow parity generation passed. Run interrupted during Windows GNU check. Resumed that check successfully and exercised 84 fault/control pairs. Cross-compilation only.
