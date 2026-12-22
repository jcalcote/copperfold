# V04 · Repair stubs and clear routed copper

2026-12-22 · [Contract and public references](../specs/retro-v04-cleanup.md) · [Plan](../plans/retro-0.5.0.md) · baseline 5fe6d8e. Isolated Linux copies.

## Baseline

- C1. In a disposable four-layer KiCad Dual, removed the second VCC segment and blind via. Imported, moved source away and reopened native PCB1. First track and locked routed semicircle remained. CLI reported DRC_UNROUTED alone. Open-ended arc escaped DRC_NET_ANTENNAE.
- C1. Added a straight 2 mm J1 stub to routed Power IO using stdio. Exactly one DRC_NET_ANTENNAE measured 787402 native, required 0. Via constraints_set and ECO, project 1.999997 mm produced required 787400 and still failed. 2 and 2.000003 passed. Net scope refused all three. The Altium rule's net-level description establishes the check. It does not settle per-net editing. See DC-209.
- C3/C4. Stdio reverse VIN12 duplicate cleanup single and all left 35 and 34 tracks respectively. F1, VIN12 and All unroute from original left 32, 34 and zero. Stale retry refused and Undo restored exact copper.

## Design

Independent challenge 07f91964 required explicit arc and topology expectations, Messages targeting and safe repair, rejoin undo granularity, duplicate via review, chooser and lock behavior, and component versus connection traversal. Added tagged controls and pinned conservative engineering choices. DC-098 and DC-207–209 cover separate goals. DC-090 room work remains with V11 and selected segment editing with V10.
Independent recheck approved 082ae210d5184e2e99253a4e260428f4237a78d2. Verify parity cross-links at acceptance.

## Desktop baseline

C3/C4 isolated Power IO plus reversed VIN12. MCP attached to visible desktop. F1, Net, All, Clean VIN12, Clean All produced 32/34/0/35/34 tracks respectively. Stale request rejected and exact tracks/vias restored after each Undo. Design → Netlist → Clean Single Nets showed one on hover, Enter applied it. Blank click opened chooser, Escape twice and Ctrl+Z. Route → Un-Route → Net. Blank click, vi Enter remained pending with VIN12 and VIN_FUSED. ? Enter showed names and attached read retained all 36 tracks. vin12 Enter left 34, eight vias and one open. Esc, Undo, save.

C1 isolated J1 stub. Tools → Design Rule Check put Net Antennae under Electrical instead of Manufacturing. Public manufacturing chapter also lists online application, absent for this rule here (DC-207). Batch → Messages → double-click zoomed to selected stub. Measured 2 mm, required 0. Delete invalidated targeting and attached read showed 35 tracks, eight vias, no findings. Run DRC, Undo and Run DRC showed original finding.

C2 clarification. The two-contact policy limits the search to the two endpoints. Explicit complete-route requests may trim a dangling arm at one endpoint with no existing copper at the other, per the tagged one-ended regression. A desktop click into free space is an intermediate edit. Wait for rejoin before trimming and retain an accepted waypoint on cancellation. The public source requires preserving via-ended stubs and leaves this click distinction open.

C1 destructive counterexample. Replaced VIN12 with a single polyline F1 → J1 → 2 mm free end. On 5fe6d8e Messages double-click and Delete removed the working connection too. Attached read showed 34 tracks, eight vias and DRC_UNROUTED. Ctrl+Z, Route → Un-Route → Connection, hover on free arm, Enter and Esc. Attached read and native reopen verified 35 tracks, eight vias, straight F1–J1 intact, no DRC. Independent Gerbonara readback matched within 0.001 mm including 19 plated holes.

## Candidate cdaa1a7c5d7efc49449abbb98b7a02f84021f8e0

- Dual open arc now reports antenna length 3654799 native (about 9.283 mm) and DRC_UNROUTED. Additional Dual import with bare locked first track, unlocked second, locked arc and blind via. Selected top arc using stdio Connection. Missing lock choice refused. Keep retained locked track, arc and via, Include removed all. Undo restored every PCB field except revision in both cases.
- X11 Messages double-click and Delete on the shared record now refused and directed to Connection. Attached MCP confirmed revision zero with the stub. Manufacturing tab listed Net Antennae. Batch exclusion produced no visible errors while attached drc_run retained the antenna. Re-enabled and repaired the free arm with Connection. Attached read and save/reopen showed 35 tracks, eight vias and no findings. On the isolated faulty board raw generation produced drc.json with the error and local release_prepare refused with DRC_NET_ANTENNAE and no delivery folder.
- X11 Ctrl+W, J1, Tab, Remove Net Antennas, Resume, waypoint. Attached read 37 tracks and two antennas. Hover F1, Shift+D twice, click, Escape. 36 tracks and no findings. Undo restored 37 tracks and both tips, second Undo restored original 36 and one tip.
- Returned C1/C4. Independent review showed the terminal cap of a short final record could hide open and via-ended antennas. A track grazing F1 off center on the way to an open tip remained unsafe for Delete, since the measured length could equal the whole record. J1 Component unroute also crossed a changed-net F1 pad and removed downstream routing. The other Power IO scope, duplicate, locked, history and native checks passed.

C3/C4 X11. Locked later via at (33.5,12) in Power IO through MCP. Route → Review Duplicate Vias listed both stacks. Remove Duplicates kept six vias including the locked one, no findings. Undo. Route → Un-Route → All with Keep Locked removed all tracks and retained just this via. Include Locked removed everything routed. Attached read found seven opens in both cases. Undo restored 35 tracks and eight vias. Repeated duplicate cleanup, save, close, stdio reopen. Confirmed all track records identical, later locked ID retained, no DRC.

## Correction 3d2dc8182f4d0f2a8ea84ccfc260fd5d1ddc253a

Independent approval after all three reproductions. Four split positions, reversed records and terminal via controls now measured 800000. Off-center 3949606,4824409 case measured 803088. Guard refused breaking a live connection. Foreign and unassigned destination pads preserved downstream tail. Scope, duplicate, history and native controls passed. Implementation ran 163 engine and five desktop diagnostics tests.

- Final X11 variant ended at 3750000,4824409 to avoid a nearby clearance finding. Double-click located 603829 native. Delete refused, attached read revision zero and original connection retained. Separate 700000 + 100000 stub reported 2.032 mm. Double-click and Delete left 35 tracks, eight vias, no findings. Recheck and undo.
- Repeated four-layer Dual open arc and locked span tests, project limits, faulty release gate and eight one-shot MCP combinations (both verbs, loop removal off, trim off, tracks and with_vias). Rejected stale replay and exact track Undo. Independent readback of completed X11 trim after native reopen found just two VIN12 legs, 36 tracks and eight vias total, clean DRC. CAM matched within 0.001 mm including 19 plated holes.
- Boundaries. Partial routed arcs cannot be removed. Contact topology on curves uses chords. The open straight measures to the projection of the pad center on an off-center land. Arbitrary grazing copper and full plane topology remain unverified. Earlier W08 and W09 records cover remaining menu entries. No new exhaustive run of every context, lock prompt or platform.

Linux v04A on 3d2dc818. Pinned formatting, locked workspace build, Clippy all targets with warnings denied, 1321 active tests passed, 33 ignored. Desktop and MCP smoke, parity generation (130 workflows) and Windows GNU check passed. Session ended during rule exercise. Resumed only that step and verified 84 paired faults and controls. No native Windows or macOS run.
