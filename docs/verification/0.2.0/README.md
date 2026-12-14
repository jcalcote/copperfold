# Copperfold 0.2.0 preview verification

Local Linux x86-64 checks on 2026-12-14. Tests used disposable project copies.

- The workspace passed formatting, build, 235 standard tests and Clippy with warnings denied. The seven simulation tests also passed with the solver-dependent tests enabled.
- The 0.1.0 compatibility fixture passed two save and reload cycles with an empty ECO. Downloaded the published 0.1.0 Linux archive, verified its SHA-256 file and opened both shipped examples in 0.2.0. Each passed ERC and DRC, saved and reopened for ECO inspection.
- Full project import on a private two-layer design produced five documents, nine sheet occurrences and 208 physical components. All 160 connectivity groups matched. The raw layout reported 18 DRC findings and three microvias. This checks connectivity and import reporting, without certifying fabrication readiness.
- All four saved experiments ran against the freshly imported project with the packaged solver. The divider produced 0.802568 V, the input model produced 1.185829 V, and the reset experiment returned 516 transient samples and 181 AC samples.
- Built and extracted the optimized Linux preview. With PATH empty and no solver override, the package check ran the bundled AC sweep. In an isolated X11 window, opened the extracted Power IO project, pressed F9, selected sample 30 and switched to Phase. The reading was −32.14° at 1 kHz. Show on schematic revealed the voltage tag and clicking the tag returned to Results. [Magnitude screenshot](power-io-ac.png)

The release CI runs the packaged simulation check on each target separately from the desktop launch tests. An automated Windows runner does not reproduce Smart App Control on a downloaded file.
