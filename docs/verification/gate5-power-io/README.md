# Gate 5 fabrication verification

**Passed on Linux, 2026-11-30.** The input was a copy of the desktop-routed Power IO board with rounded pads and cleaned-up tracks. The test added a 3.200 mm non-plated mounting hole at (3.000, 3.000) mm and reopened the native project before generating outputs. The archive contains the exact six native project files and the desktop-generated output directory. [Saved board and CAM files](power_io_cam.zip) · [Desktop Output Job](output-job.png)

## CAM comparison

Gerbonara 1.6.3 decoded each fabrication file. A separate Python implementation read the saved board and footprint library through the native reader, transformed footprint-local pads into board coordinates, and enumerated expected primitives. The comparison checks one occurrence for each primitive on each layer, including repeated geometry, with dimensions and coordinates rounded to the nearest 0.001 mm. It also expands rounded-pad apertures and checks both rectangular fills and all four corner circles. The expected silkscreen glyphs cover the Power IO fixture's designators. [Geometry verifier](../../../scripts/power_io_cam.py)

| File | Matched on the archived board |
| --- | --- |
| Top and bottom copper | 102 and 30 objects, including track endpoints and widths, pad centers and shapes, and via lands |
| Top and bottom solder mask | 43 and 19 openings with matching positions and dimensions |
| Top silkscreen | 519 designator strokes with matching positions and widths |
| Board outline | Four closing perimeter segments with matching endpoints and widths |
| Plated and non-plated NC drill | 19 plated hits and one non-plated hit, with matching positions and tool diameters |

The same comparison passed on the original Gate 4 desktop archive, the routed golden fixture and the post-ECO starter. A negative control displaced just the non-plated drill by 0.002 mm. The comparison rejected it with the missing and unexpected coordinates.

## Shared desktop session

The Linux desktop opened the saved board in an isolated software-rendered X11 session. Clicking **Generate Outputs** produced nine job files and the output manifest. The CLI and the stdio MCP tool then requested exports from the running owner to separate empty directories. All ten files matched by name and SHA-256, including the DRC report and manifest. PCB document revision was 50 and session revision was 0. The archived manifest SHA-256 is `94c14935278677caaa41bd9678dd3f5dc57edab8d271ba65862f7e7b29050057`. A second run on a mounting-hole copy of the routed golden fixture also matched across all three clients. [Adapter comparison](../../../scripts/verify_output_adapters.py)

## Faults and recovery

- Extending the LED_A track toward R1 pin 1 produced one `DRC_CLEARANCE` on that pad and track. Restoring the vertices cleared it.
- Removing the IO_IN branch to TP4 produced one `DRC_UNROUTED` identifying TP4's pad and the nearest surviving IO_IN track. Both fault exports reported `validation_failed`. Restoring the branch produced a clean `drc.json` and a `passed` manifest. The regression checks exact object UUIDs.
- Moving the mechanical hole onto a via triggered `DRC_DRILL_COPPER`. An out-of-range mechanical drill coordinate failed generation after the Gerbers and plated drill were staged. The final directory remained absent and the generator cleaned up its staging directory.
- In a separate disposable Linux CLI session, GDB stopped the generator at the final directory rename. Killing that process left a hidden staging directory and no published destination. A fresh CLI export succeeded at the same destination and passed the independent geometry check. A hard kill can leave the staging directory for manual cleanup.

## Reproduce

Run these commands from the repository root with gerbonara 1.6.3 installed in the active Python environment.

```sh
python scripts/verify_outputs.py
cargo test -p eda-engine --test reference_board
unzip docs/verification/gate5-power-io/power_io_cam.zip -d /tmp/power-io-cam-review
python scripts/verify_outputs.py --desktop-output /tmp/power-io-cam-review/outputs
```

For a live adapter comparison, open the extracted project in the desktop, generate to a new empty output directory, and leave the session running. Pass the manifest path and that newly generated directory to `python scripts/verify_output_adapters.py`. The archived output retains its original session identity.

This evidence covers software geometry and project-defined DRC on the two-layer fixture. Physical fabrication, electrical operation, Windows/macOS desktop behavior, and a mounting-hole placement tool remain open.
