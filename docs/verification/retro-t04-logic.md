# T04 · Mixed-signal driver and logic

[Contract](../specs/retro-t04-logic.md) · [Plan](../plans/retro-0.3.0.md) · Linux x86-64 X11 · 2026-12-22.

## Baseline

Disposable routed Power IO. Supplied power-io-logic.edasim and single-net bus replacement each returned 1,600 samples through packaged ngspice 47. CLI and stdio MCP matched all samples. IO_IN and IO_OUT both followed 0101100 at the seven midpoints (0 and 5 V). Revision unchanged.

DC-136 on the T02 driver. Replaced two discrete EN and EN2 pattern sources with two separate one-bit buses following ordinary VCC and LINE. GND reference, 0 to 3.3 V, 10 ms words, 01110 and 00110. X11 F9 then Sources & probes → Remove bus on EN. When monitoring both currents with a limit on I(V4), F9 complained about a missing I(V4) instead of maintaining the EN2 link. With only I(V3) monitored and limited to −2 mA through 1 µA, F9 silently passed on EN2. I(V3) now started sinking current at 20 ms instead of 10 ms. No design edits.

Power IO J3 mapped drain 1, gate 3, source 2, MOS body explicitly 2. Signed drain current in both packaged CLI and MCP. At ±5 V drain, ±2 V gate, level 1 threshold ±1 V and KP 1m gave ±0.500 mA. JFET VTO −2, BETA 1m with gates −1 V for N and +1 V for P gave ±1 mA. Independent standalone ngspice PJF at +1 V gate returned −1 mA with VTO −2 and approximately −6 pA with VTO +2. Preserve the model's signed parameters.

## Design review

Returned 011e1448. Blocking D3 define driven net and reference identity across consecutive changes and number reuse. Major D1/2 clock edges, DC and AC, validity and recovery, D4 staggered channels, loading, units and review state, D5 nested JFET and explicit body assignment, D1–5 map public entries and separate event primitives. Reviewer approved a9db248e including DC-149. A MOS body copy is explicit. Falling pulse support remains.

## Desktop and numerical checks

- D1/D2. Power IO Sources & probes. Removed IO_IN pattern, + Digital bus, − Bit, chose IO_IN with 5 V and 1m word time. The two-digit defaults failed F9 with the required width. Entered 0 1 0 1 1 0 0 and clicked Run. Reopened saved experiment via CLI, 1,600 samples, both selected labels retained. Output from −0.01887 to 5.06681 V passed the original range.
- D3. The formerly silent deletion now leaves both buses, with the limit dependency displayed. V3 at 16.33 ms stayed −1.222 mA. Removed the limit, chose Forget waveform and then removed EN. Results showed the load without a new V3 selection. On a second copy kept only the V4 measurement. Removing the preceding bus preserved the measured EN2 drive as V3. Zero current at 16.18 ms, −1.222 mA at 29.38 ms. Save setup as and CLI reopen retained EN2, I(V3) waveform and matching limit. 3,058 samples.
- D4. Generated fifteen synthetic parts with MCP. Five Darlington sinks, Relay NO and 240 Ω loads with 5 V supply and 12 V switched line. Ordered EN1–5 one-hot 3.3 V bus words following an idle word, 10 ms each, idle through 80 ms stop. Load crossings of 6 V at 16.733, 26.741, 36.741, 46.741 and 56.741 ms, one load at 11.995 V per active interval, all ended at 2.88 µV. All MCP and CLI data equal. X11 F9 restored five saved strips. Originally read 1,4,5,2,3 in solver order. Corrected display read 1 through 5. Resized, scrolled and dragged shared cursor to 48.04 ms. Only LOAD4 high.
- D5. J3 on Power IO. Models → Load SPICE file → NMOS. Mapped D/G/S 1/3/2. Tie body to source copied 2. Rechecked mapping, removed previous divider check and added IO_IN 2 V source. F9 read I(V1) = −500 µA as expected. CLI reopened the saved setup with identical result. The isolated KDE chooser initially displayed a session service warning and partially overlapped the floating dashboard. Used its filename field. No native macOS or Windows interaction.

Five-channel fixture built over stdio MCP with synthetic pins and pads. Each switched load used 240 Ω and each relay used the default template, 12 V switched input, 5 V sink circuit. Active words were 10000, 01000, 00100, 00010, 00001 after initial 00000, then 00000 through stop at 80 ms. All measurements were simulated using the packaged ngspice 47 executable.

## Independent implementation review

Accepted 2e471671. Synthetic 1 kΩ and 2 kΩ loads, three buses, disabled source and independent saved setup work. Measured −3 and −0.5 mA across V3/V4, V2/V3 and V1/V2 after removing preceding drives. All 256 alternating words, interpolation and final hold passed. Indirect ideal loop rejected, parallel current accepted. Seven dashboard and nine engine controls passed including six gate tables, Schmitt memory, shifted loaded buffer, release, discrete and nested JFET and separate MOS body. Reviewer inspected mappings and reset behavior. Architect ran the interaction checks above. Properties → Edit Model re-entry and alternate source commands for this specific fixture remain unverified. See DC-149 for event model work.

## Late D4 correction

The original X11 Schmitt Cap field clipped the significant digit of 0.00000000001. Retested f1208b08. The shorter exact representation 1e-11 fits. Changed Rout to 30 Ω, reviewed again, reselected Schmitt, F9 returned 1,600 samples, saved setup retained Rout=3e1 and Cap=1e-11. Independent egui measurements showed 32.8 points needed instead of 91.2 in a 68-point field. Reviewer verified exact bit retention for 10 pF and a longer value across all nine logic templates and approved f1208b08. Long arbitrary precision inputs may still scroll horizontally.

Grouped gates target/retro/t04B passed formatting, locked workspace build and tests (1,194 passed, 33 ignored), all-target Clippy with warnings denied, desktop and MCP smoke, parity and Windows GNU compile check. Opt-in solver coverage above.
