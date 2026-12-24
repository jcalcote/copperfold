# 0158. Preserve analyses independently of their presentation

2026-12-24 · [S10](../specs/012-s10.md) · [coordinate policy](0157-study-measurements.md)

A setup describes a repeatable experiment. A Simulation Data document captures what actually ran, including the original sample coordinates for each pass. Save generated documents explicitly as versioned .cfsdf under Simulation. Keep a document usable without the original solver. Result files can include device models and circuit data. Treat them as design artifacts when sharing.

Keep measurements tied to their source series. Changing a title, comparing a different revision or removing a plotted line must leave the acquisition intact. A copied or imported trace does not acquire schematic identity by having a matching label. Allow cross-probing only with evidence of a current, unique origin. Use a content digest to detect changed inputs and corruption. A digest cannot authenticate authorship or certify a physical prediction.

Commit only complete passes to a capture. An interrupted run records expected coverage and the reason for stopping. Missing passes preclude overall success. A lock prevents rerun replacement, including of a partial capture. A late result must respect edits made since launch. Protect on-disk documents independently from this in-memory replacement decision.
