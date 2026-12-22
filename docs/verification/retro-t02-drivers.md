# T02 · Repeated driver and switched load

[Contract](../specs/retro-t02-drivers.md) · [Plan](../plans/retro-0.3.0.md) · 2026-12-22. Disposable Linux x86-64 X11. No private design data.

## Independent control

Built a native project using MCP with synthetic numbered KiCad pins and pads, all pins wired to named nets. U1 pins EN OUT GND VCC EN2 OUT2. K1 VCC OUT LINE LOAD. J1 LOAD GND. J2 VCC OUT2. Assigned U1 twice to Darlington sink pins 1234 and 5634, K1 Relay NO, J1 and J2 Load. Used the default template constants. Excited VCC 5 V, EN 01110 and EN2 00110 at 10 ms per bit, LINE sine 34 V peak and 1/60 s period. Measured current into U1 pin 3 and LOAD relative to GND. Ran 60 ms, 20 µs step. This is an illustrative analog simulation with ground in common.

At a1b1f24 CLI and stdio MCP agreed point for point. First samples at or after 5, 21 and 51 ms were +7.76 µV, +33.91693 V and +3.06 µV. At 30 ms the shared return was −90.9376 mA, agreeing within 1 µA with −(5/73 + 5/250 + 6.6/2700) A. Holding EN2 low changed that to −69.7153 mA, relay still on. Holding EN low and driving only EN2 gave −21.2222 mA and 8.14 µV at the relay load at 21 ms. The three runs preserved revision. CLI verify rejected conflicting pulse or sine modes on the pattern, zero period, invalid characters, 257 bits, shorted source, identical or absent differential nodes and duplicated pin set with swapped order. Accepted single 0, single 1, 256 ones and reversed differential terminals.

## Design review and baseline

Returned d5fb5519. Blocking G4 dependent defaults, formal override scope and expression validity. Major G1/G2 post-reopen channel independence and template identity, G3 independent drives and complex subtraction. Approved 2efff1c9. Reproduced J3 DIVIDER with two nested CELL instances. Each CELL declares R=1K HALF={R/2} and uses two series HALF resistors. Setting only the upper R=3K gave 2.5 V rather than 1.25 V. Duplicate overrides and undeclared global overrides also returned results.

X11 F9 on synthetic four-part driver returned 3,082 points. Clicked LOAD − GND graph near 5, 21, 51 ms and read 7.755 µV, 33.984 V and 2.832 µV. Models → Generic model… displayed device menu. Esc retained assignment. Entering zero Ron reverted to 10 Ω and invalidated review. Changed first channel to 20 Ω, reviewed and ran. + Channel made six assignments and F9 refused duplicate pin set. Removed last row. F9 restored operation. At 30 ms shared pin now read −82.685 mA. Disabled EN2 and reran with five traces. Enabled and removed EN2, F9 showed the renumbered line source and the same return graph. Saved single.edasim with the two independent sink digests.

## Implementation review

Returned 1c71574c (application and engine diff against a1b1f24). Independent Power IO J3 CLI and MCP gave −6 mA combined, −1 mA after removal and −11 mA with one changed assignment. Swapped duplicate failed. Focused checks covered template defaults, phase, floating domain, driver, waveform, invalid input and nested divider. Reviewer left X11 and the complete historical driver over MCP to the architect. Separate physical channels on repeated sheets belong to the hierarchy checks.

- G4 blocking. TOP H T L, R1 H L 1K, B1 T L V=1 2 gave 12 V. V(H L) merged node names. With A=2, {A}2 became 200 in B and R values.
- G4 blocking. Undefined CTRL on S1 H T CTRL L M driving 1 kΩ got 5 µV. B1 T L V=V(X) with undefined X reached a singular solve.
- G3 major. X11 selected Sine over Digital pattern on enabled EN2. Run reported “Choose one waveform” even though only Sine was selected. Pulse from Sine worked.

## Independent measurements

Replayed the three original CLI / MCP driver cases and CLI negative controls. Nested divider gave 1.25 V, rejected duplicate R, unknown Z and R/0. With OUT2 as reference, J1 LOAD to GND, VCC to OUT2 at 1 V and LOAD to GND at 3 V, the isolated domain failed DC path. Adding a 1 GΩ reference via U1 pins 4 and 3 gave 3 V differential. Pattern 01 rose from zero at 9.990 ms to 0.33 V at 9.991 ms, then held 3.3 V through stop. At +1 V offset, 34 V peak and 60 Hz, maximum sine error was below 2.42 × 10⁻¹³ V. Power IO 1 kΩ / 100 nF, 1 V AC, both lead orders matched ±(1 − 1/(1 + j2πfRC)) within 10⁻⁸ across 91 samples. At 1 kHz measured 0.532018 V at 57.858° and −122.142°.

Reopened a native disposable driver with U1 pin 6 current added. Models → first Ron 0, Return, F9 blocked. Typed 20, accepted mapping. Relay pickup equal to 0.8 V release blocked. Restored 3.5 V, re-reviewed and ran. Saved edited.edasim. First digest changed from 419a768cc to 0e7a236b8. Removed first U1 assignment. Verify required a connected source. Disabled its EN stimulus, removed the now floating relay and LINE source and ran F9. Saved second.edasim. Second channel preserved reviewed state, digest 419a768cc and pin order 5634 across both saves. Its pin 6 trace measured 20 mA around 30 ms in both runs.

## Correction

Independent reviewer accepted a4edd8d3. Verify rejected every malformed expression and undefined control above. Switch with forward-connected control gave 4.995 V. Nested divider, spaced voltage expression and independent J3 channel cases passed. All 16 source-mode transitions passed. Architect repeated CLI and MCP controls on the corrected binary and tested valid V(H) / 2, V(H, L) + {A} and V(H)*{A} at 2.5, 7 and 10 V. X11 switched EN2 from pattern to Sine, Run returned 3,075 samples. Pulse then Digital pattern via F9 showed the new waveforms. No simultaneous-mode error. Separate focused suite ran all 32 simulation tests with ngspice. Windows and macOS interactions untested. DC-145 and DC-146 retain adjacent supplier capabilities outside the original template and local dialect workflow.

Grouped gates target/retro/t02A passed formatting, locked workspace build and tests (1,187 passed, 25 ignored), all-target Clippy with warnings denied, desktop and MCP smoke, parity generator and Windows GNU compile check. The opt-in simulation suite above includes the solver-dependent tests.
