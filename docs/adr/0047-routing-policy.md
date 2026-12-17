# 0047 · Board routing rules and fabrication profiles

Accepted 2026-12-17. See [physical rules](../specs/physical-rules.md).

Source rules already transfer through ECO. Physical layer identifiers, placed component IDs and drill pairs belong to the board. Store net classes, ordered physical overrides and fabrication limits together on the PCB. Applying the draft replaces one validated policy at the expected revision. Undo restores the previous policy. This avoids transferring a PCB edit back through a schematic ECO and preserves existing projects without an override.

Resolve each independent property in priority order. A net can belong to more than one class. A width override must leave unrelated via and spacing rules effective. A fabrication profile sets lower bounds even when a higher priority design rule asks for less. A clearance applies from both sides of each common layer. The larger requirement wins. The router and checker use the same resolution functions.

This qualifies [0046](0046-lamination-review.md). Lamination remains advisory unless the designer opts into a specific construction. A forbidden drill span then gives a DRC error and blocks a new routed transition. Existing copper remains editable. Selecting a profile does not certify a manufacturing process or change the board stack.

A referenced net, layer or component must keep its identity. Remove references before a destructive ECO or stack change. Automatic reassignment could silently change which copper a rule controls.
