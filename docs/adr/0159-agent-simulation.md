# 0159. Separate agent estimates, engineering review and simulation evidence

2026-12-24 · [S11](../specs/012-s11.md) · [MCP](../specs/mcp.md)

A local circuit can compile correctly while being difficult to follow. Report electrical discrepancies against requested pin groups separately from suggestions about short label-only links. Leave drawing decisions, including deliberate named connections, with the designer.

Keep agent experiments tied to a verified revision and a specific setup in the desktop-owned session. Use the same compiler, fitting and measurement routines as the desktop. Expire handles when the input changes. A saved experiment needs its own reproducible setup and a result intended for preservation needs [Simulation Data](0158-simulation-data.md).

Treat a fitted model like a proposal. Require the observations, source, terminal assignments and independent check points to survive the trip to desktop review. Return an unreviewed setup for explicit handoff. Check local evidence and occurrence identity again when used. The engineer decides whether the cited datasheet, measurements and operating range apply. Neither a matching digest nor a review flag proves authorship, authenticity or performance outside that range.
