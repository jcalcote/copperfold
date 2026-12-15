# Power IO desktop example

This copy of the [routed regression board](../power_io_routed/) ships in preview packages. It retains the same project identity. Work on a copy and keep the two versions in separate directories.

The original demonstrates 12 silk-to-mask failures when checked at 0.05 mm. This version moves the 17 designators, removes two coincident ground vias, tents all six remaining vias on both faces and uses 0.25 mm drills at (40, 15.5) and (40, 16) mm.

Applied minimums in mm are 0.15 silk to mask, 0.15 silk to silk, 0.10 silk stroke, 0.25 drill diameter, 0.25 hole spacing, 0.125 annular ring and 0.075 mask sliver. These are example settings. Check the intended fabricator’s process before manufacture.

On 2026-12-14, Gerbonara and Shapely confirmed the original 12 affected top mask openings and found no top silk closer than 0.15 mm to an opening in the revised Gerbers. The preview_board integration test checks the original fault count, clean ERC and DRC, and an empty schematic-to-PCB comparison on the revised example.
