# 0019. Keep candidate models with symbols and reviewed assignments with experiments

Accepted 2026-12-14. Extends [0017](0017-scoped-simulation.md).

An imported part can have multiple SPICE definitions. Package pin numbers alone cannot establish terminal order or applicable operating conditions. Following [Altium's model verification workflow](https://www.altium.com/documentation/altium-designer/circuit-simulation/verifying-preparing-project) reviewed 2026-12-14, offer editable suggestions and require review before execution.

Store provider source and digest in the project symbol library. Copy the chosen definition's file into each saved experiment for offline reproducibility. Updating a part cannot silently replace an experiment's model. This duplicates bounded data and requires users to review file licensing when sharing projects. Parse a restricted numeric dialect and emit a fresh deck. Unsupported features must surface to the designer. A failed model import must leave usable CAD available. Record cited DC comparisons separately from human model review.

## Source preservation · 2026-12-24

[V1–V3](../specs/012-s03.md) extend the snapshot decision. A definition carries the decoded source, optional Windows-1252 tag and digest of the supplied bytes. UTF-8 remains the untagged default. Reconstruct and validate original bytes at the persistence, verification and export boundaries. A preview approves decoding only for that exact source revision. Pin mapping and model suitability still need separate review. Legacy comments can expand in UTF-8, so both representations must fit the file limits. Store the original inheritance declarations and resolve them into independent numeric devices for the solver. This preserves supplier comments, line endings and related definitions on export.
