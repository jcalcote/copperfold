# R03c · Drawing navigation and command interruption

2026-12-21 · [Contract](../specs/retro-03-navigation.md) · b0d815b · Initial design 4688ac6b. Independent design review approved 4abcbc90 on recheck of D1–6. Implementation and independent desktop verification remain open.

## Design review

Independent inventory compared the tagged UI and editor sources with the [public references in the contract](../specs/retro-03-navigation.md). The proposed corrections in 4abcbc90 correspond to these findings in order.

| Finding | Risk in 4688ac6b | Required correction |
| --- | --- | --- |
| D1 major | Fit captions conflate PCB extents, presets and centered zoom unspecified | Exercise each editor menu, Home, scale and region operations. |
| D2 major | Timing alone can merge distinct drags or split one | Check boundaries, auto-pan lifecycle and independent pane history. |
| D3 major | First match can resolve the wrong unit | Resolve owner and root, test Messages and place next action at target. |
| D4 blocking | Pause could silently commit or lose work | Compare geometry and undo across the four tagged edit modes. |
| D5 major | Wheel alone misses existing settings | Check each control and carry actual tool effects into R03d, R05 and R06. |
| D6 minor | Delivery and processing conflated | Check mixed input and OS event delivery independently. |

[DC-023 through DC-027](../plans/deferred-capabilities.md) track adjacent goals from the navigation chapter, editor preferences and shortcuts. R03d retains filtered-only view bounds. See DC-001 through DC-003 for reset, transfer and shortcut authoring.

## Architect exercise · Linux X11 / KWin · 2026-12-21

Disposable fixtures/power_io_routed copy NavPower. Initial navigation build, before independent implementation review. Local images below are in target/retro/panels.

- Interaction NV1–2. Middle vertical drag paused for 480 ms mid-gesture. Z → Zoom Last restored the original schematic viewport in one step. PCB Ctrl+PgUp, Z → Select, out-of-range 5 and valid 1, Ctrl+wheel, right-then-left vertical drag, Ctrl+PgDn, Z → Area with opposite corners and Zoom Last. The schematic and PCB before/after canvas crops matched independently (nv-base/nv-restored and nv-fit/nv-area-last).
- NV3. J → J3 → Enter selected and framed the schematic part with a Messages entry. PCB J → Pad → J3-3 marked the visible pad without a camera jump. See nv-j3 and nv-pad.
- NV4. The two-layer test initially appeared to ignore Ctrl+Shift+wheel. Independent capture between synthetic XTest press and release showed Top then Bottom (halves.png). On a four-layer copy the implementer saw Top → Mid 1 → Mid 2 and the reverse with opposite direction (target/retro/nav-build/states.png). Pinned winit 0.30.13 X11 event_processor.rs:1059–1094 maps each synthetic button 4 or 5 event including release to a step. Physical scroll axes follow a different path at 1149–1167. No debouncing introduced. Real hardware cadence unverified.
- NV5. GTK drop with a missing middle path before hover opened nothing. Retrying with the valid pair opened First.edasch then Third.edapcb with Third active (nv-missing and nv-pair). The implementer also removed the middle file *after* hover and verified both valid files, named error and Ctrl+O recovery on restoration. See target/retro/nav-build/{missing,delivered,picker2,retry}.png. Pre-delivery failure remains upstream in winit 0.30.13 X11 dnd.rs:166.
- Design result. Revision 0 throughout the architect exercise. Recursive comparison of NavPower against the routed fixture after close showed no differences.

On staged ce17186d I used the tagged routed Power IO copy NavTag. Ctrl+W, Shift+F1, Escape, J1 GND start, Tab, middle drag, click elsewhere and Shift+F1 retained the paused route. Dismissing help, resuming, toggling clearance with Ctrl+W, pausing again, resuming in Properties and cancelling twice left revision zero. Recursive comparison after close matched the original tagged fixture.

The gear exposed wheel settings. Assigning Ctrl twice disabled Apply and OK with a visible diagnostic. I swapped Ctrl and plain vertical wheel, applied, restored page defaults and cancelled. Plain wheel zoomed on the PCB, and again on the schematic in NavPower after restart. Restored defaults with OK. See nv-paused, nv-conflict and nv-restart in target/retro/panels.

## Implementation review · ce17186d

Independent reviewer tested contract 4abcbc90 against the staged change on 7c7667c. Linux Xvfb, disposable Pages and Power IO. Changes requested. Both cases can modify geometry unexpectedly. Return together for correction.

| Finding | Reproduction | Expected result |
| --- | --- | --- |
| IR1 major NV1–2 and NV4 | Drag U1 at default PCB fit, Z, release inside Zoom, Escape. Preview stranded. Subsequent empty drag committed U1 and tracks. | Fresh explicit placement click or safe cancellation. No unrelated drag can commit. |
| IR2 major NV3 | Ctrl+PgDn on schematic, Ctrl+W, J C2 Enter, Enter again without moving, move and finish. Wire anchored at physical pointer. See target/retro/nav-review/{wrong-origin,wrong-commit}.png. | Use the displayed Jump destination for keyboard and pointer activation. |

Ten focused tests passed. Reviewer exercised three Zoom Last steps, sheet switching, cross-sheet rejection during wire, recovery, Undo, root Jump, Ctrl+right zoom, Z Select 0.001, Ctrl+PgUp/PgDn, route width, help, Tab and cancel, held footprint release during Tab, and stationary click on U1-1 starting VIN_FUSED. PCB Enter concludes a path without sampling a new point. No independent native X11 drop or physical-wheel observation. Split-unit and ambiguous root tests, simultaneous owners, alternate menus and full screen bounds remain outside that exercise.

Architect multi-owner control. On a disposable five-project group I set distinct PgUp anchors on Second and Multi. Returning to Second restored the exact earlier canvas crop. Jump → New Location with X 100 and Y 50 mm centered a target. Switching to Multi and using Zoom Last restored its own original crop. Closing left all group files unchanged. Local images nv-owner1, nv-owner1again, nv-xy, nv-owner2 and nv-owner2last.

## Corrections · 2e173345

The shared build, 25 focused tests and package Clippy passed. See target/retro/nav-build/{build4,test4,lint4}. Architect retested Ctrl+W, J, C2, Enter and stationary Enter, moved to preview the segment, then cancelled. The preview started at C2 rather than the prior physical pointer (target/retro/panels/nv-final-wire.png). File comparison remained clean. A component Jump locates its reference point and does not imply an electrical pin connection.

Independent reviewer repeated both failures with a fresh Pages copy on Linux. IR1 fixed. Z dismissal and the empty drag left the preview at revision zero. A new click committed the component and tracks exactly once. Undo and cancellation recovered. IR2 fixed. Enter committed the displayed wire geometry from C2 and Undo worked. Jump to U1-1 followed by stationary click still started VIN_FUSED routing. Six focused Zoom and Jump tests passed. See target/retro/nav-review/ir*.png.

The [X11 delivery gap DC-028](../plans/deferred-capabilities.md) is still open for backend work. No credit for the undelivered case or for physical mouse, macOS or Windows interaction. R03d, R05 and R06 retain the required settings effect checks. Additional coverage remains due for multipart navigation, ambiguous roots and the remaining control and interaction combinations before any full parity claim.

Grouped Linux acceptance on 2e173345 passed fmt, locked workspace build and tests (1,037 passed, 20 ignored), all-target Clippy with warnings denied, desktop and MCP smoke, parity generation and Windows GNU compile check. Logs under target/retro/navA.
