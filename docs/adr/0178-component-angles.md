# 0178 · Use one orientation for placed component geometry

2026-12-25 · [M8N5](../specs/013-m08n5.md) · [Evidence](../verification/013-m08n5.md)

A component can arrive from a board at a fractional angle. Rounding at the file boundary would move pads, drills, captions and mechanical bodies relative to their connections. Baking placement into a library definition would make an ordinary edit or side change unsafe.

Store a normalized orientation in integer millionths of a degree, measured counterclockwise. Interpret the source angle once and preserve its precision through all consumers. Preserve absolute pad angles when deriving local offsets. Rotate from local geometry on each edit, with exact cardinal operations. The command boundary accepts numeric degrees, including existing integer inputs. Display a signed editable value. The relative rotation dialog uses the documented 0.001° step. A rotation around an independent pivot changes the origin as well as orientation.

Whole-degree component and designator records use existing CFB fields. Fractional records use dedicated required fields. Reject conflicting representations. A reader that predates the new fields must fail visibly if it cannot preserve the orientation. Preserve independent position output on imported standalone PCBs without relaxing schematic linkage checks for synchronized projects.
