# Routing around obstacles on the Power IO boards

Verified December 4, 2026 in the Linux desktop using disposable copies of the [catalog board](../../../fixtures/catalog_power_io/) and [routed Power IO board](../../../fixtures/power_io_routed/). Each series started with its checked-in copper. The gestures used the PCB canvas in an isolated X11 display with software rendering. The behavior reference was Altium's public [interactive routing documentation](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive), checked the same day.

## Slide the J1–J2 rail around D1

Open the catalog PCB, select **HugNPush Obstacles** in PCB Properties and grab the horizontal +5V rail. Two pickup points demonstrate the difference.

- Grab the rail immediately above D1-C and drag toward the pad. The pointer identifies D1-C as the obstruction and the rail holds its last clear position. Releasing commits that position. Undo restored the rail. Repeating the drag and pressing Esc left the revision unchanged. [Blocked slide](catalog-blocked.png)
- Grab farther right, between D1 and R1, and drag down past the pad row. Both ends stay attached. The rail gained shoulders around the fixed pads and displaced LED_A. GND and IO_IN kept their original vertices. Re-grabbing the middle and dragging above and then back to the original height restored the exact original two-point rail. Undoing those return gestures brought back the detour for save and export. [Rail and displaced LED trace](catalog-hug.png)

## Slide and reconnect copper on routed Power IO

Open the PCB on top copper. During route placement, use **Ctrl+W** to start and **Shift+R** to cycle conflict modes without dropping the active route.

1. In HugNPush, drag the middle horizontal segment of LED_A between D2 and R1 downward by about 1 mm. Only LED_A and the adjacent GND track changed. Undo restored both. [Slide on the populated board](power-slide.png)
2. Delete the LED_A connection and start a new route from D2-A toward the R1 pad on that net. In **Walkaround Obstacles**, the preview detours around a fixed pad. Cancel left the revision unchanged. Repeating and finishing the route produced six vertices and kept neighboring copper fixed. [Walkaround preview](power-walkaround-preview.png)
3. Delete the short VIN_FUSED branch between TP1 and C1. Start at TP1 and point at C1. Walkaround identifies the blocking GND track. With the pointer still on C1, cycle to **HugNPush Obstacles**. The preview now shows a path and the displaced ground track. Click to finish. One Undo restored the pre-placement state and Redo reinstated both changes. [Blocked in Walkaround](power-walkaround-blocked.png) · [Same pointer in HugNPush](power-hug-route.png)

## Reopen and fabrication checks

Both edited PCBs reopened in fresh desktop sessions. DRC reported zero violations on each. The routed Power IO board retained 35 tracks. Compared with its initial copper, it had two replacement connections and a reshaped GND track. The [regression tests](../../../crates/eda-engine/tests/hug_routing.rs) also exercise reversing a slide on both sides of a fixed via in eight directed orientations.

Gerbonara 1.6.3 independently parsed the fabrication files generated from the saved projects. The geometry comparison matched the native board to 0.001 mm. Counts below are parsed drawing primitives and drill hits. [Geometry readback implementation](../../../scripts/power_io_cam.py)

| Edited board | Top / bottom copper | Top / bottom mask | Outline | Top legend | Plated holes |
| --- | ---: | ---: | ---: | ---: | ---: |
| Catalog | 20 / 6 | 8 / 6 | 4 | 164 | 6 |
| Routed Power IO | 104 / 30 | 43 / 19 | 4 | 519 | 19 |

The planner supports local 45° detours and can refuse tight geometries that require a different path. Existing vias stay fixed. Arc hugging and automatic via displacement remain open. Windows and macOS desktop gestures were outside this verification run.
