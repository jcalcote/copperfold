# 0167. Keep graphical schematic assignments separate from manual PCB membership

2026-12-25 · [Contract](../specs/013-m08k2.md) · [Earlier bus transfer](../specs/013-m08i.md)

Store editable schematic directives and their source interpretation. Evaluate their scope from the current design. A native Blanket and a KiCad rule area can cover the same space yet affect different objects. Preserve the distinction visibly in Properties. Resolve class and exclusion effects separately from the source component fields, so that moving or disabling a region can restore the underlying state. A class marker never names or joins a net.

Use project generation and comparison options and a reviewed engineering change order to transfer class membership. The schematic remains the authority for its contributions. On the PCB, distinguish membership supplied by the schematic from pre-existing membership and independently controlled class rules. Removing a directive must preserve every independent contribution. Reject ambiguous or unsafe updates with a reason. A disabled comparison preserves PCB state. A later comparison must still be able to show pending differences.

A reference to KiCad Default in a custom rule depends on which class dimensions a net still inherits. Retain that source information for later membership changes. Derive the effective scope again after an ECO including new single-pad nets. Verify actual resolved clearances, not just displayed class names.
