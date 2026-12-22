# V15 · Automatic routing checks

2026-12-22 · Linux · [Contract](../specs/retro-v15-batch.md) · [Plan](../plans/retro-0.5.0.md).

72722b1 controls. Real stdio on batch_reference six lanes at revision zero, only Top. Default and Via Miser each 390.40 mm, 64 bends, two passes. Orthogonal 465 mm, 46 bends, zero diagonal segments. Global 345.84 mm, 60 bends in one pass. Each connected all six without vias. The board stayed unchanged through the previews.

Barrier with both outside layers enabled, 50000 nodes and one pass. Zero and one via budgets each left two open with no proposal to apply. Two allowed produced 80 mm and four vias. Shortened KiCad Dual VCC on separate copy, source moved, Default Top added exactly 1 mm in one straight track, retaining locked arc, original tracks and blind via. For both successful cases, stale apply refused, Undo and Redo compared all board fields except revision, saved board reopened identically with clean DRC.

Stdio lifecycle control. Pause, Cancel and apply refused. Immediate restart during cancellation may say wait for the current job. Poll until finished, restart and verify previous ID refused. On the next run paused after two completions, resumed and stopped. Reviewed two completed and four remaining while the PCB still had zero tracks. Applied, stale replay refused, Undo restored all fields except revision.

The same D1 endpoints on the six-lane board by net, connection and a narrow area with both pads directly on its boundary yielded the same 46.21 mm six-bend trial. Applying the area job left five unrelated opens. Undo and Redo restored the snapshots.

Design returned 5696addf on scope entries, saved strategies, restart and stop, exact replay, electrical controls and pass editing. Approved a7ccb3ce with G1–6. Both pad and airwire require Enter for Net. Related deferrals DC-231, DC-241–244.

X11 baseline. All → Continue to Auto Route All, unchecked two inners and Bottom. Reset then restart and Pause at two routes, Stop while paused. Preview 153.42 mm and 30 bends. Attached session still had six opens. Apply partial results added D4 and D5 (16 and 18 vertices) with four opens. Ctrl+Z restored all six opens.

The recovery test counts the incoming owner toward the eight-connection limit. Seven displaced owners were reinserted with the eighth request. A ninth rolled back to the original eight. Added independent API and Gerber checks in verify_planning for one via below the required budget, full reviewed and applied conductor field comparison apart from fresh IDs, and the new request schema.

## First review

Returned ef1be9b5. Independent probes found missed component attachment through an 18 mm stub, inconsistent serialized command acceptance after removing one track and proposal, understated progress during coupled and timed jobs, and stale strategy labels. I reproduced six accidental full-board previews over stdio. A positional empty batch, positional empty scope or a null class, connection, layer or room requested all six nets. No Apply. Added regression checks to verify_planning.

X11 on this candidate. All, preflight, Default, Top only. Pause at 33%, Auto Route menu switched to Resume, Stop from menu retained D4 and D5. Six opens until Apply partial results, four after, six on Undo. Repeated uninterrupted at 390.40 mm and 64 bends. Save All and reopen matched the attached board with six Top tracks and zero findings.

On a disposable copy created two placement groups, a Channel room and Alpha and Beta classes. Component Class → both ends with Left and Right previewed six. Net Class both selected highlighted and previewed four. Net via Enter over pad selected D0, Enter over airwire selected D2, one straight route. Enter over room selected Channel. Room Actions → Auto Route Room and Component Actions → Auto Route Component each previewed six. Area first corner displayed resizing rectangle, right-click cancelled. Between rejected a single selection and previewed six after box-selecting both connectors. Esc and attached readback confirmed revision zero, six opens and zero copper tracks.

## Grouped corrections

Independent retest approved df76dfbcd2ff5db28075c4f4c63ec0bdbecea62a and 8bebeb6e. Through an 18 mm stub, component and Between found two lanes, Connection one, existing copper survived. The engine refused deletion from both serialized proposal and track lists without history and accepted an unchanged round trip. The consistency check assumes trusted local transport. Electrical progress reported the active net and both completed lanes together. The independent probes repeated six-lane benchmarks, strict Global, Stop, Undo, stale and analysis refusal, power at 600, 599 and 0 mA, insufficient drill, protected and already routed mates and 42.001 mm timed lanes. Scratch evidence under target/retro/v15ind. Implementer reran 30 batch and 11 planning tests. Setup profile names and draft labels checked independently in code.

## Corrected build

Live stdio refused all six malformed scopes and empty net selection before work. Repeated the six-lane, interrupted, barrier, subset and imported bridge controls including save/reopen. Global with strict orthogonal and via preference completed six without diagonals at 438 mm on Top. Analysis-only reported 24 cells, no proposals, Apply refused. Classes requested four. Room, On and Between each requested six on the two-connector board. Seven retries accepted, eight refused. Default and Global via-barrier script compared every received track and via field except fresh UUIDs, verified stale rejection, DRC, four drills and two Gerber layers.

X11. Setup → Edit routing strategy. Duplicated Via Miser, changed Main, observed Custom unsaved and cancelled. Duplicated Global, named audit15, added and inserted retries, saved, collapsed editor and OK. All → Continue restored audit15. Enabled only Top and clicked Analyze. Clicked D1, yellow endpoints and line, 24 pressure cells, revision zero. Route All in Scope, 345.84 mm and 60 bends, six optimized. Applied, Undo restored six opens, Redo and Save All. Reopened identically with no findings. A fresh process loaded audit15 with both retries and no project selection, layers or ratings. Changed via preference on first retry, moved down, updated and removed the saved strategy. Started a new job, Reset, switched to General Orthogonal and restarted. Previewed 465 mm and 46 bends. Escape left revision zero. Code and focused tests cover malformed preferences.

First build exercised the ordinary scope and partial Apply interactions. Corrected build exercised profile, restart and global controls. Keyboard and mouse variants beyond those listed, Power ratings edits, stopping during electrical preparation, larger jobs and other native platforms unverified visually. No licensed observation. DC-087 covered by the bounded V14 guided and V15 batch checks, including protected imported features, failure and recovery. DC-243 and DC-244 remain separate.

v15A · Pinned formatting, locked workspace build and tests, all-target Clippy with warnings denied, 1418 passed and 33 ignored, MCP and desktop smoke, parity 142 workflows and seven snapshots, Windows GNU all-target compile and 86 active fault controls passed. Stale X socket :90 failed desktop startup. Repeated from desktop smoke on fresh Xvfb :103 with unchanged code. No native Windows or macOS test.
