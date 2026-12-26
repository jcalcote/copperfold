# 0184. Preserve unresolved contacts independently of migration history

2026-12-26 · [M9](../specs/013-m09.md) · [Verification](../verification/013-m09.md)

An import can faithfully preserve a design whose symbol requests an electrical terminal that the assigned package does not provide. Filtering the unmatched pins out of a comparison can hide a wiring defect. Creating a land can change fabrication.

Compare every logical and physical endpoint. Require agreement with the exact supplied package definition before retaining this exceptional mismatch. Preserve the missing numbers in optional native footprint details, the electrical pin on its original net and the original physical geometry. Do not manufacture a pad or guess an alternate package. Keep a live electrical diagnostic until the discrepancy is resolved. Reject unexplained missing contacts and disagreements among the remaining physical groups.

Keep analysis evidence and optional log detail as a historical snapshot of conversion. Users may move the project or remove the report. Recompute live checks from the design independently of that history. A successful comparison of connected groups cannot certify the result for manufacture.
