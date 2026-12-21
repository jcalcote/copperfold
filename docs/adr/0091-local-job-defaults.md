# 0091 · Preserve plotting intent when reusing standalone jobs

Accepted 2026-12-21 · [R01d2c](../specs/retro-01-job-default.md)

A standalone Output Job can list both outer foils without identifying the source board. This could mean all copper on a two-layer board or the outside pair on a multilayer board. The file alone cannot answer. On adoption require an explicit choice per ambiguous profile. Carry the decision across board creation, stack edits and reopening. Preserve historical inference for existing jobs without that decision. Treat PCB prints independently from fabrication plots.

Rebind generic generators to the receiving project. Refuse settings tied to a particular source or unsupported dependencies before adoption, including inactive jobs. Save a destination-owned copy with new identities. The shared engine checks the inputs of the chosen operation. Release validation still considers assigned checks even when their reports are unlinked.
