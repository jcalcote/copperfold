# Q08 · Probe the working schematic offline

[Contract and sources](../specs/retro-q08-probes.md) · [Plan](../plans/retro-0.2.0.md) · Linux x86-64 X11, 2026-12-22. Disposable Power IO copies only.

## Design and baseline

Independent review returned 62143ba3. Major P2/P3 required real transient navigation, highlighting and recovery, P1 enable and placement management, P2 signed readings, edge stacks and pass ownership. Minor P4 required numeric and runtime provenance controls. Accepted amended 5cc20ea5. DC-137 and DC-138 record adjacent scope. DC-134 also covers interactive result documents.

At ec04276 used Simulate → Place Probe → Current, missed in empty space, then placed at R1 pin 2. Added LED_A on the adjacent wire. F9 showed four AC traces. Operating Point showed stacked V, A and W tags, all zero as expected for the bypass with DC excitation zero. Placed the other current at pin 1. The dashboard lacked per-probe disable and independent pre-run location. Baseline packaging copied files based on presence.

## Independent numerical control

Reused the Q07 synthetic divider on a separate native copy. LED_A feeds R1 pin 2, +5V is just the net name at the junction, C2 pin 2 is grounded. Both parts modeled as resistors. Before and after adding four current sensors, CLI returned the same 4 V supply, 1 V junction and −1 mA into the source. R1 reported +1 mA and +4 mW on pin 2, −1 mA and −1 mW on pin 1, hence 3 mW dissipated. C2 returned +1 mW and zero, ground end −1 mA. For the transient checked every point of the junction voltage and both signed R1 currents against a unit trapezoid scaled by 1 V and ±1 mA. Rise 0–2 µs, fall 1002–1004 µs. All 11,017 samples agreed within 1e−8 absolute in SI units.

## Interactive controls at 1ce9f92c

- Simulate → Place Probe on a separate divider. Empty space and a non-pin current click kept placement active. Placed +5V on the vertical wire and I(R1-2) at its physical terminal. Clicking the wire tag opened Sources & probes with the F9 prompt. Clicking the current name before running centered and highlighted R1.
- F9 transient, 1.5625 µs requested step and 5 ms stop. 3,236 samples. At samples 0, 7 and 8 the voltage was 0, 0.5 and 1 V at 0, 1 and 2 µs. Current at samples 7 and 8 was 0.5 and 1 mA. Right-clicked the current waveform name → Cross Probe to Schematic and saw highlighted R1. Its tag returned to sample 8. +5V → Show on schematic centered and highlighted the anchored wire. Clicked its tag to return. No static AC or transient values on tags.
- Disabled current, changed high to 2 V, reran from dashboard. Two traces and peak 0.5 V. Faded current marker. Saved off.edasim (both anchors, one disabled current), reopened via Project setups, enabled and reran. Three traces, sample 8 now 0.5 mA. Remove cleared current and preserved voltage. Changing setup prompted for the unsaved experiment.
- Loaded unanchored 2 V and 4 V DC passes. Selected second pass, showed on schematic, right-dragged R1 pin 2 to lower canvas edge. Clicked all three rearranged labels separately. Each returned to the correct reading, +4 mW, +1 mA and 4 V. Hide Probes hid all tags, clicking their old location did nothing. Restored, clicked again, chose first pass. Tags now read +1 mW, +500 µA and 2 V.
- Extracted the stripped Linux debug package outside the repository to a writable path containing spaces. With PATH empty and override unset ran bypass with all three clients. At index 30 read 1 kHz, 0.846733 V and Phase −32.141908°. Show on schematic selected the wire, tag returned to Phase and index 30. Removed solver temporarily on this copy. F9 cleared graph and named installation and override remedies. Restored solver, F9 recovered. Logging decoys confirmed adjacent before PATH, override before adjacent and a failing explicit override stopped instead of silently falling back.

## Independent review

Returned 1ce9f92c. Blocking P1/P3. With both C1 and C2 renamed C?, a C2 anchor on +5V could report 62.83 µA at 100 Hz from VIN_FUSED. Major P2/P3. In 800 × 300 bounds 130 × 22 tags 13 and 14 could overwrite tag 1 while the first click target survived. Major P4. One-byte ngspice.exe accepted on a cross-target package.

## Retest b9d09106

Independent approval after all three reproductions. Different packages named C? now reject both probe and deck. Multipart siblings retain shared identity. All 14 tags fit, no invisible click target at saturation. Missing, wrong and matching digests on a truncated Windows solver rejected. Native solver and its trusted digest passed. Retested the analytical controls above.

- In the five-instance test, opened IO_IN_Zone1 from Results and returned via tag, chose Zone3 and navigated to its physical sheet. Placed pin current at U2_Zone3 pin 2. F9 on synthetic diode model showed 10 mA, 720.001 mV and 7.2 mW. Switching to Zone1 showed only 600.001 mV. On the divider dragged the marked +5V segment off its anchor. F9 refused with “Missing or changed +5V anchor · re-place the probe” visible on Sources & probes. Ctrl+Z restored marker, F9 solved again.
- Repeated the extracted desktop walkthrough, CLI and stdio MCP plus logging decoys. Verified package smoke, target solver tree and build script byte comparison. Linux solver SHA-256 8aac7d5235e6799be226f3b650c6866cb58343f7aaeda7de992043bf97553d76, source archive 004b2f7af4c862ed56a89a353e87889b58c21a5a56d13f45a9138d681c3f5dad. README includes sparse acknowledgments and fallback modification. Missing, empty and invalid variants for each of five files rejected. Current local debug archive SHA-256 a67f67e41a7ef4cfa307b3704e9f7caf0430af14c4ac4fe73cbd94c6d8d7514b. This uncommitted candidate was tested by diff hash. Q09 owns optimized packaging.
- Keyboard and mouse exercised through isolated Linux X11. Physical input, unexercised alternate entries, live Altium comparison, Windows and macOS runtime unverified.

Accepted locally. Batch b9d09106, logs target/retro/q08A. Formatting, locked build, Clippy all targets denying warnings, workspace tests (1,179 passed, 22 ignored), MCP and desktop smoke, parity generation and Windows GNU compile check passed. Focused 25 engine and nine desktop simulation tests including opt-in cases passed.
