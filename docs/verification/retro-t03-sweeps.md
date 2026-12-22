# T03 · Sweeps, limits and waveform comparison

[Plan](../plans/retro-0.3.0.md) · [Contract](../specs/retro-t03-sweeps.md) · 2026-12-22. Linux x86-64. Used disposable copies of Power IO and synthetic T02 driver.

## Baseline

Real stdio MCP simulation_run and CLI simulate produced equal arrays on supplied supply sweep, reversed sweep, 0–0.3 by 0.1, 0–75 °C by 25 and seeded Monte Carlo. Forward 1.125, 1.1875, 1.25, 1.3125 and 1.375 V with only first and last out of bounds. Reverse order exact. Decimal range included fourth endpoint. Temperature-independent divider stayed at 1.25 V. Signed −5 V source at ±5%, eight passes seed 42, gave identical repeats between −1.272518 and −1.190220 V. Seed 43 differed. Project revision unchanged. Rejected −300 and 1,200 °C.

X11 Sources & probes → Sweep / Monte Carlo → Source 1 DC. Entered 250m in Step, got 250 and a range error. Correcting to 0.25 worked. Created a limit from IO_IN and edited to 1.15–1.35 V. Also retaining the original 1.25 ± 0.001 V reference gave four failing passes. Pass 3 showed 1.25 V and −1.25 mA on J3 in the schematic. Clicked voltage marker to return to Results. Removed the DC check and reran. Two failures remained. Save setup as manual.edasim reproduced CLI output of supplied sweep byte for byte. Monte Carlo showed ten passes, first source 5.03412 V and 1.25853 V divided.

## Design review

Returned 504c2e33. Blocking W1/2/5 require proof of actual parameter changes beyond reported metadata. Major W3 pin failure counts, inclusive extrema and independent comparison semantics. Major W4 add normal SimData presentation commands, shortcut scope and recovery. Major W1–5 distinguish task substitutions, units and persistent display order. Minor W2 preserve repeatable defaults and use direct percentage arithmetic. Adjacent charts and advanced sweeps tracked by DC-134/135 and DC-147/148.
Design recheck approved a059891c. Both additional register entries are present.

## Independent numeric and display checks

Power IO bypass with the 1 mA AC source. Swept C2 at 50, 100, 150 nF then R1 at 500, 1,000, 1,500 Ω. Also varied both in eight uniform passes, seed 42. Matched CLI and stdio MCP, compared the reconstructed complex rail voltage to 0.001 R / (1 + j2πfRC) at 91 frequencies per pass. Absolute error below 10⁻¹⁵ V. The upper magnitude limit of 1 V matched actual maxima.

Reversed current source terminals and drove −1, −2 and −3 mA DC. Got 1, 2 and 3 V and +1, +2, +3 mA return. A 2.5 ± 0.5 V reference failed only pass 1. Inclusive bounds 1–2 V and 0–2 mA failed together only on pass 3. CLI and MCP agreed and preserved revision.

T02 transient driver with additional EN and EN2 probes and VCC at 4.5, 5 and 5.5 V returned 3,082, 3,081 and 3,083 samples. X11 maximized dashboard, dragged on the secondary strip and set sample 1098. Pass 1 showed 21.0023 ms, 3.3 V EN, −82.068 mA shared return and 33.917 V load. Pass 3 gave −99.763 mA at the same sample. Matches independent CLI values.

The initial CLI used ngspice 47 KLU. Packaged ngspice 47 Sparse produced one extra adaptive sample per pass (3,083 / 3,082 / 3,084), with the same driver readings at the selected time. The packaged solver also passed the CLI and MCP voltage, signed current, AC and Monte Carlo comparisons above.

## X11 implementation controls

Entered 250m over the default Step. Verified five passes through 5.5 V. Entered x, F9 blocked with Invalid Step. Revert invalid fields then 300m gave four passes ending at 5.4 V. Selected pass 3 and IO_IN, Delete removed the last strip. Wave → Add Wave restored it without a run. Right-click name exposed Remove Wave and Cross Probe to Schematic. On the signed current example, two failing passes with distinct reasons, First failure went from pass 3 to pass 1. Edit → Delete and Wave → Remove Wave kept the limit rows, DC comparison and pass count.

In the 780 × 685 driver dashboard, right-click plot → Add Wave To Plot → LOAD − GND, wheel scroll and drag on that strip moved both cursors to sample 1095 (20.9423 ms, EN 3.3 V, load 33.957 V). Saved waves.edasim. The waveform list had EN first and LOAD − GND second, without samples. Reopened with the copy as adjacent setup. F9 restored both strips. Changing to pass 3 displayed 3,084 samples and returned to time zero.

Injected a solver exit on invocation seven of a 5-pass study using a disposable launcher around ngspice. F9 once completed, F9 again reported Pass 2 with no stale waveform or partial results. Dashboard Run then recovered all five passes including the two limit failures.

## Implementation review

Returned 7f7ff644. W3/W5 blocking. A saved inclusive bound equal to pass 46 of a 48-pass, seed 42, 5% Source 1 DC study on the divider, P(J3-1) at 0.0066763800661975604 W, failed on reload. Independent parser check showed a one-unit change in the last place. Architect reproduced on a second copy. Reviewer also exercised five solver tests, display removal, reverse, zero-ending, nonintegral, 64-pass and negative ranges. Verify rejected a later absolute-zero pass and disabled or incompatible targets.

Independent retest accepted f90ba041 (Cargo manifest and application/engine diff). Exact JSON floating-point round trips preserve the original bounds. Reviewer passed the saved study twice and failed both adjacent values, preserving strict comparisons. All seven targeted solver sweep tests passed including a temperature-sensitive diode, independent equal passive draws and passive impedances. Architect repeated exact CLI and live MCP comparisons including pass 46. With Phase selected at R1 = 1 kΩ the dashboard seeded +5V limits from voltage magnitude (approximately 0.01591–0.9980 V). F9 showed two other failing passes.

Untested paths include alternate plot shortcuts, native macOS and Windows interaction. DC-134/135/147/148 retain broader capabilities. A saved empty selection uses the original default-display representation. Display removal leaves the data available.

Grouped gates target/retro/t03A passed formatting, locked workspace build and tests (1,190 passed, 29 ignored), all-target Clippy with warnings denied, desktop and MCP smoke, parity generator and Windows GNU compile check. Solver-dependent sweep tests ran separately above.
