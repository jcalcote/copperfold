# Dragging a routed PCB component

The Linux desktop exercised both component placement modes on disposable copies on 2026-12-02. Each drag used mouse input in the PCB editor. Readback through the shared session compared component transforms, track vertices, pads, vias and DRC results. Public Altium documentation describes Move, Drag and the Connected Tracks setting. [Reference](https://www.altium.com/documentation/altium-designer/pcb/placement-editing-techniques)

| Gesture | Observation |
| --- | --- |
| Drag D1 upward on the catalog board | The through-hole LED moved to approximately (18, 18.5) mm. Its GND and LED_A terminals followed it. J1 and the SMD resistor R1 retained their connections. DRC returned zero findings. Ctrl+Z restored the component and all four original track paths. |
| Hold, then cancel | While the mouse was down the desktop showed both reshaped traces. The owner still held the original placement and paths. Escape followed by release preserved those original values. [Preview](preview.png) |
| Drag D1 into the supply rail | The preview reported a clearance conflict. Release preserved the original placement and copper. |
| Choose None (Move) and move D1 down | The traces stayed in place and DRC reported two unrouted connections. Undo restored the original board. |
| Choose Connected Tracks and repeat | D1 moved to (18, 13.5) mm. Two traces changed, both retained their far connections, and DRC returned zero findings. Save All and a fresh desktop open reproduced the same placement, tracks, pads, vias and checks. [Committed board](placed.png) |
| Drag C1 on the 17-component routed fixture | Moving the 0603 capacitor from (15, 11) to (14, 12) mm reshaped five top-copper track records. A route remained connected at its fixed via, all eight vias retained their positions, bottom copper stayed fixed, and DRC returned zero findings. [Routed fixture](capacitor.png) |

## Fabrication check

On the relocated catalog board, the desktop fabrication Output Job produced six Gerbers, a plated drill file, the DRC report and manifest. Gerbonara checked geometry at 0.001 mm. The independent layout expectations included a square cathode land at (16.73, 13.5) mm, a round anode land at (19.27, 13.5) mm, and a 0.8 mm drill at each center. The parsed top-copper strokes connected the cathode to J1 and the anode to R1. The legend moved with the footprint.

To repeat, start from a copy of the catalog project, move D1 to the stated position, save the project and generate the fabrication Output Job. From the repository root, use a Python environment with Gerbonara 1.6.3.

```sh
cargo build --locked --workspace --all-targets
python3 scripts/verify_catalog_board.py "$work/design.edaproj" "$work/outputs" --led-at 18 13.5
```

The engine regression cases exercise failed-edit atomicity, no-op and undo behavior, preservation of route identities and layers, and refusal to detach a pad that touches the middle of a trace. These runs establish the supported workflow on Linux. General obstacle avoidance and automatic branch reconstruction remain outside the connected-drag implementation.

## Pad pickup and entry

On 2026-12-02 the Linux desktop opened a fresh copy of the catalog fixture. With Smart Component Snap off, dragging D1 and then R1 down to the 16 mm row produced one straight 0.25 mm LED_A segment. Session readback showed the ends at both transformed pad centers and zero DRC findings after each drag. At export precision, Gerbonara found the segment from (19.270, 16.000) to (30.125, 16.000) mm. All six Gerbers and the plated drill matched the saved native geometry at 0.001 mm. Engine tests repeat the drags in both orders, undo the second drag and exercise a deliberately offset entry. [Board after both drags](centered-pads.png)

On a separate copy, enabling **Properties → Smart Component Snap** and dragging R1 by pad 2 brought that pad to (30.000, 16.000) mm on the 0.5 mm grid. The rotated resistor's origin landed at (30.875, 16.000) mm. Its LED_A endpoint exactly matched the pad in native coordinates and DRC returned zero findings. [Pad pickup](pad-pickup.png)
