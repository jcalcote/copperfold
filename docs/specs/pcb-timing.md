# High-speed paths and tuning

Phase 7 · 2026-12-17 · [Decision 0052](../adr/0052-signal-timing.md) · [Acceptance](workflow-matrix.md#w08-40)

## Try a routed project

Run `cargo run --locked -p eda-engine --example signals_reference -- /tmp/timing-boards` with a new directory. Open `usb/completed/sample.cfproj` in the desktop and double-click the PCB.

1. Open **Design → xSignals** or xSignals in the PCB Nets panel. **From two-pad nets** adds paths for unambiguous connections. **Add xSignal** lets you select individual endpoints. Use **Reverse** to order a leg. **Add series leg** continues through another pad of the same component on a different net. Specify each net once. Check the actual circuit before treating two pins as a series connection.
2. Select each path from the dropdown. Enter the same **Matched group** for related paths. Enable the group's length or delay mismatch limit on a member. The strictest enabled member limit applies to the group. The editor compares the longest with the shortest member. Set absolute bounds per path if needed. A single-member group needs another path. **Point to point** checks for extra pads and branches. Apply, then reopen to highlight an existing path.
3. In **Impedance and delay profiles**, add a row for each signal layer used with a given profile name. Enter that name on the path. Enter fabricator-supplied target impedance, width and optionally pair gap, and a propagation rate in femtoseconds per millimetre. For example, 6000 fs/mm means 6 ps/mm. Supply separate rates for package and barrel travel. Package lengths are in µm per physical pad and are shared by paths. Values enabled in the interface are editable examples. Obtain the correct values for your stack.
4. Choose **Route → Interactive Length Tuning** for one lane or **Interactive Diff Pair Length Tuning** for both. Click a straight track on the active layer, move along it to position the preview and click to commit. Right-clicking a trace and selecting the command opens settings directly. Tab opens settings during placement. Set added length per lane, lobe count, flat spacing and side. The preview shows affected lengths and timing issues. Esc or right-click cancels the live preview. Ctrl+Z restores the geometry as one edit.
5. Run DRC. Inspect DRC_HIGH_SPEED alongside pair skew, clearances and unrouted nets. The geometry guard rejects blocked or locked changes. Timing violations remain reviewable during incremental work.

## Interpretation and limits

- **Routed** sums all straight track centerlines on the member nets. **Path** follows the unique centerline route between pad centers on each leg. Vertices split runs at T junctions. The graph connects layer nodes along each via. An ambiguous pad, disconnected endpoints, a cycle or routed arc requires review. Coincident copper boundaries, pad interiors, planes and non-vertex crossings do not define additional graph paths.
- **Signal length** adds path length, traversed via foil-center distances and specified pin lengths. An implicit two-layer board uses the default stack. Unused barrel stubs are excluded. Missing pin lengths contribute zero. Series-device internal delay is excluded. Multiplying each contribution by its assigned rate gives estimated delay. An absent required rate displays a dash and fails an active delay budget. The model does not predict waveform quality or propagation from material names.
- **Impedance** records external targets. Checks compare actual track widths and the effective preferred pair gap with supplied values. Geometric gap and uncoupled limits come from [pair rules](pcb-signals.md). Impedance solving, automatic stack synthesis and impedance-aware width selection remain open.
- **Reference continuity** requires the projected track capsule inside the union of retained polygon and plane copper on the named reference layer and net. This conservative screen includes pad breakouts and antipads. Review launch warnings manually. **Return via radius** checks a different nearby via on the specified reference net with a retained copper contact on each selected reference. A nominal layer span alone is insufficient. It does not prove a low-inductance return.
- **Max parallel** limits the sum of all qualifying same-layer stretches for each net and opponent. **Within** is the inclusive edge gap. Enter both limits in µm. Read the largest sum in mm. Overlapping projections count once per opponent. Splitting either trace does not reset the total. Differential pairs are excluded. [X08](retro-x08-signals.md) changes earlier longest-run results without changing stored settings.
- Automatic tuning targets use active minimums and the longest group member for enabled matching rules. The delay deficit uses the selected layer's rate. Review maximums and any competing constraints in the preview. A matched pair accordion adds equal length to both lanes. Tune the short lane separately for intra-pair mismatch. Use a straight common run with room for 45° bends. Offset translates the pattern along the run. Locked tracks, inadequate space and new physical conflicts block placement. For the supported shapes and movement along a baseline see [length tuning patterns](pcb-routing.md#length-tuning-patterns).

## MCP and evidence

Read `eda.signal_report` for timing (stored plan) and paths (measurements, notes, issues and object IDs). Use `eda.signal_tools` with expected_revision and a spec. Timing replaces the complete plan. Preserve other paths and profiles when editing. Dimensions are in µm, delay bounds in ps, rates in fs/mm. The schema lists all fields. Track segment indices start at zero.

```json
{"action":"timing","plan":{"paths":[{"name":"DATA","legs":[{"start":"<pad UUID>","end":"<pad UUID>"}],"profile":"Outer","max_ps":350}],"profiles":[{"name":"Outer","layer":"top_copper","fs_mm":6000,"width_um":250}]}}
```

```json
{"action":"tune","tune":{"track":"<track UUID>","segment":4,"paired":true,"added_um":2000,"lobes":2,"flat_um":1500,"offset_um":0,"reverse":false}}
```

Run `cargo test -p eda-engine --test timing`. After a debug build run `python3 scripts/verify_timing.py` with Gerbonara 1.6.3 for independent measurement of exported copper.

Public references reviewed 2026-12-17 include Altium [high-speed design](https://www.altium.com/documentation/altium-designer/pcb/high-speed-design), [length tuning](https://www.altium.com/documentation/altium-designer/pcb/high-speed-design/length-tuning), [high-speed rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/high-speed) and the [KiCad rule reference](https://docs.kicad.org/7.0/en/pcbnew/pcbnew.html). Copperfold uses an explicit path editor, supplied profiles and bounded accordion placement. Live Altium behavior remains unverified.

## Preview and targets · 2026-12-22

[V12 decisions and public references](retro-v12-signals.md) · [Evidence](../verification/retro-v12-signals.md). Right-click two selected pads and choose **Create xSignal from Selected Pins…**, or define the legs explicitly in the xSignals editor. Inspect every series leg before applying, then use Highlight to check the endpoints.

The local planar track total omits vertical transitions. The signal measure follows the actual path and includes traversed foil distances. Copperfold withholds an incomplete path instead of adding Manhattan estimates for missing connections. Supply propagation rates for delay checks. Missing data on an active delay budget is a finding.

The 2026-12-22 acceptance used the original fixed 45° accordion. [M8U](013-m08u.md) supersedes its placement controls and adds persistent sizing handles.

Use automatic matching only on paths with known deficits. Review the tightest absolute limit before accepting a proposed target. Equal additions to two lanes preserve a pre-existing length mismatch. Tune only the shorter member to correct it. A manual addition can deliberately create a mismatch. Review the gauge and check DRC after the edit.

An automatic solo or paired edit must respect the final group and pair limits. For delay matching Copperfold projects the added delay separately for each affected lane. A routing batch can temporarily exceed group skew while constructing private candidates. It checks the completed group before offering a proposal.

### Reading exposure through MCP

In `eda.signal_report`, check each path’s `parallel_status` before using `parallel_mm`. Only `measured` represents a usable number, including a real zero. Other states are `disabled`, `pair_excluded` and `unavailable`. A positive result identifies `parallel_measured_net` and `parallel_opposing_net`. For series paths inspect `parallel_excluded_nets` too. This local metric covers only the selected path and same-layer straight segments.


## Retained pattern commands

2026-12-25 · [Altium Length Tuning](https://www.altium.com/documentation/altium-designer/pcb/high-speed-design/length-tuning) · [M8U](013-m08u.md)

Choose **Manual** for an absolute target, **From Net** or **From Diff Pairs** for a routed reference, or **From Rules** for the intersection of applicable requirements. Choose a row under From Rules to use a particular bound or matched group as the target. Selecting one still checks the other limits. The minimum and maximum for a group come from its other members and tightest skew. Choose All applicable constraints to resume automatic targeting. References are measured again when an edit is applied. The paired reference uses the longer lane. Inspect the selected xSignal, its ranges and assigned delay rates. Where no xSignal exists the reference uses planar copper. The gauge shows projected length during preview and measured length on selection. **Clip to Target** solves for the requested addition. With clipping off an excessive excursion produces an overrun warning and blocks the edit. Fixed teeth must fit at their chosen height.

**Add length** is an explicit per-lane increment. **By height** generates geometry at the specified amplitude. Both can deliberately increase mismatch. The PCB still reports skew. A second single-lane addition can split off a free orthogonal straight lead outside an authored pattern. Each union then owns its own trace. The older `tune` action remains readable.

For MCP, start from the latest PCB `eda.document_get` response. Send `eda.signal_tools` with the matching revision and one of the following specs.

- `place_pattern` takes the legacy `tune` selection (track, segment and paired flag) and a `profile` for geometry and target. Dimensions in the profile take precedence. Shapes are `accordion`, `trombone` and `sawtooth`. Styles are `mitered_lines`, `mitered_arcs` and `rounded`.
- `revise_pattern` takes the union `id`, its revised `profile` and optional `layer`. Copy the complete profile from `board.patterns`. The goals are `increment`, `height`, `manual`, `from_net` and `from_rules`. An absolute manual goal and a per-lane increment both use `target_um`. A reference uses the net UUID in `reference`. A height edit uses `height_um`. The optional `rule` is the selected source label for From Rules. For Trombone, `height_um` is the return length. The optional `run` selects a zero-based primary baseline leg on revision.
- `pattern_style` takes distinct pattern `ids`, a common `style` and optional `layer`. All selected edits must succeed together.
- `remove_pattern` and `explode_pattern` each require a single union `id`. Re-read the PCB after each transaction for current object identities and measurements.
