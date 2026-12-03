# Power IO repair workflows

## Replace a routed connection

On 2026-12-03 the Linux desktop opened a copy of routed Power IO. With Bottom active and the other layer hidden, selecting and deleting the short GND track between (33.5, 10) and (33.5, 12) mm opened the connection. The shared DRC returned one `DRC_UNROUTED` for two GND islands. Interactive Routing picked up the interior of the adjacent bottom diagonal near (35.5, 14) mm. The destination ring identified the existing GND via at (33.5, 10) mm. Clicking it committed the repair. [Preview](track-to-via.png)

Readback showed the new Bottom track ending at the exact via center, unchanged via count, and zero DRC findings. Undo brought back the open connection. Redo, Save All and a fresh desktop open retained the same 35 tracks and eight vias with zero findings. The engine regression also deletes a mixed track/via selection, rejects non-copper members atomically and restores the original objects on undo. [Regression](../../../crates/eda-engine/tests/reference_board.rs)
