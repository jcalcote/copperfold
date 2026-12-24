# 0155. Keep shared simulation waveforms and samples in the experiment

2026-12-24 · [S7](../specs/012-s07.md) · [scope](0154-simulation-scope.md)

A bench may drive the same circuit several ways. Save each graphical source and its two attachment points with the experiment. This keeps the board and library independent of the instrument configuration. It also means moving a source is a setup edit and the user attaches it to existing nodes. A separate history covers these edits.

Share a named waveform within a setup. Validate each drive against the named definition before dispatch. Preserve local polarity, enabled state, terminal locations and source identity. Controllers name their independent voltage source. Solver identifiers remain internal. Generated data must survive a source rename or a different folder without redirecting a waveform, sweep or saved check.

A file source holds bounded numeric samples and the last import path for explicit refresh. The path may disclose local directory names when sharing a setup. A solver run never needs to access it. Digital words use the same snapshot principle. Invalid refresh must not replace the prior data. Simulating those words as piecewise analog voltages cannot predict event resolution or high-impedance behavior.
