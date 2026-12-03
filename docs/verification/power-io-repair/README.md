# Power IO repair workflows

## Replace a routed connection

On 2026-12-03 the Linux desktop opened a copy of routed Power IO. With Bottom active and the other layer hidden, selecting and deleting the short GND track between (33.5, 10) and (33.5, 12) mm opened the connection. The shared DRC returned one `DRC_UNROUTED` for two GND islands. Interactive Routing picked up the interior of the adjacent bottom diagonal near (35.5, 14) mm. The destination ring identified the existing GND via at (33.5, 10) mm. Clicking it committed the repair. [Preview](track-to-via.png)

Readback showed the new Bottom track ending at the exact via center, unchanged via count, and zero DRC findings. Undo brought back the open connection. Redo, Save All and a fresh desktop open retained the same 35 tracks and eight vias with zero findings. The engine regression also deletes a mixed track/via selection, rejects non-copper members atomically and restores the original objects on undo. [Regression](../../../crates/eda-engine/tests/reference_board.rs)

## Repair a floating net label

On December 3 the Linux desktop placed a second label on a copy of Power IO. In Net Label mode, Tab opened Properties. The operator entered `vin12`, resumed placement, clicked empty sheet space and pressed Escape. The attached session reported exactly one floating-label error at that anchor, even though another label named VIN12 was electrically connected.

Dragging the label text onto the wire between J1 and F1 removed the error. The shared session reported zero ERC findings and zero ECO rows. Properties showed the attached position at (26.999946, 35) mm. Delete Net Label, Undo, Save All, Close Project and a fresh desktop launch retained the repaired label's ID, spelling and coordinates. [Selected label and anchor fields](net-label-properties.png)
