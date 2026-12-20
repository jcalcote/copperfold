# C7 conversion notes

2026-12-20 · Linux · [IO-001.C7 contract](../specs/cm5-c7.md) · [acceptance record](cm5-import.md#c7--io-001c7)

## Geometry and registration

Three KiCad points define a directed circumcircle in millimetres after reversing Y. The middle point selects the sweep. Each cardinal angle within that sweep splits it into spans before chord generation. Suppress nominal tangent splits within 0.001 mm of an endpoint only if the radial change is at most 0.000001 mm. Preserve the endpoints at native resolution. Limit expansion to 4,096 edges. With radius r and step θ in radians, rθ²/8 bounds sagitta. The 0.00028 mm chord budget leaves room for coordinate rounding on the default 0.001 mm plot grid. Zone and mask transfer use the same origin and require an identical native outline on curved imports.

For the revision 2 design the default Gerber has four straight segments and 252 clockwise chords. Checking each chord at its nearest point to the expected corner center and at both ends gives a maximum absolute radius error of 0.000602 mm. The target is absent from the rout. The four silk rectangles and one collapsed rectangle become 17 strokes. [Altium tracks and arcs](https://www.altium.com/documentation/altium-designer/pcb/tracks-arcs) checked 2026-12-20. Separate rectangle editing remains IO-001 0.13.0.

## Numerical limits and output

The first export encountered two triangular holes on the bottom layer smaller than one native coordinate unit in both dimensions, introduced by the floating-point minimum-width offset. Discard such offset holes before intersecting with the original copper body, so authored voids and cuts still constrain the result. Retain positive islands. Four regenerated rings had collinear reversals on the 4.3 output grid. Cancel opposite travel only on that grid for regenerated regions. This preserves winding. Collapsed regions and crossings still fail Gerber validation. The 4.3 output succeeded with validation_failed, including the new M2_3v3 open. This conversion does not qualify the design for release.

The exterior copper text exception accepts only centered, unrotated, unformatted ASCII notes in the default stroke font with square size and explicit stroke. The conservative envelope allows three em per character and per line, two additional em on every side, stroke and 0.001 mm margin. The entire envelope must clear the board bounding box. Transfer fabrication instructions from the notice separately.

## Reproduction

Run `cargo test --locked -p eda-engine --lib --test kicad_rules --test kicad_project --test registration` for the owned cases. These include major-sweep zone registration, invalid contours and text, conflicting memberships, alias swaps, wrong-net copper with a visible overlap after reopen, silk strokes, tuning groups and collapse rejection. For the external check use `copperfold project import-kicad` with the unmodified project and a fresh output directory, then `copperfold cli` with the saved project, `export` and a new CAM directory. Check the response error code, validation status and DRC report separately.

## Source checks before tessellation

Exact source endpoints must meet in pairs. The importer checks each arc against lines and other arcs in millimetres before relying on the native chord contour. At a shared endpoint, reflect that known intersection across the chord midpoint to test for a second crossing. Coincident circles require disjoint spans except at joins. In the Dual negative case the extra intersection lies about 0.204385 mm along X from the common endpoint and was hidden by the first chord.

Standalone mounting holes with attached polygon graphics require separate artwork before import. Route net fields require one value. A source net assigned to a lone no-connect pad is identified by reference, pin, name and source key in the notices. It remains netless in the native PCB. Any route referencing that unresolved assignment blocks conversion.
