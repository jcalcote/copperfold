# 0043. Derive patterned copper once for every consumer

Accepted 2026-12-16.

Store the [polygon pattern](../specs/polygon-pours.md) with its authored boundary. Construct the perimeter and the chosen families of parallel tracks in board coordinates. Union the metal before clipping and finding contacts. A display-only hatch would connect isolated pads and plot copper in the openings. A separate collection of editable tracks would lose the polygon's repour behavior.

Use required field 8 of Board/Data record 40 for the complete pour plan when any polygon is hatched or outline only, including a shelved one. A reader that only understands field 3 could silently ignore a new JSON key and manufacture solid copper. Reject simultaneous fields 3 and 8. Preserve field 3 for solid plans and omit the default pattern.
