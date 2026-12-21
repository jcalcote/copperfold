# 0087 · Distinguish absent documents from damaged projects

Accepted 2026-12-21 · [R01c](../specs/retro-01-empty.md)

An intentionally empty project and a truncated project can both have a manifest without document references. Require a versioned declaration of exactly which standard roles are absent in partial projects. Reject disagreement between the declaration and the references. Continue validating every referenced file. Fully populated projects retain their existing representation.

Use manifest membership across the session, native loader and clients. Internal inactive values enable existing typed code to retain its data layout. They have no identity, cannot be edited and must never produce engineering results. A schematic can be checked before the board is created. A board cannot be compared to an absent schematic.

Keep newly added documents in the shared session until named. Gather names before publishing anything. First save includes draft membership, new supporting files and project settings. This differs from the separate project save in the public tutorials. Coupling avoids saving an unusable project with dangling references. Protect new paths from replacement and publish the manifest last. Retain the existing per-document recovery boundary for named edits. A group of filesystem writes can be interrupted, so keep recovery evidence across process termination.
