# 0202 · Give each output job file its own save boundary

2026-12-27 · Accepted · [M9](../specs/016-m09.md) · [Review](../verification/016-m09.md)

## Context

A saved fabrication configuration needs to remain stable while a designer revises the assembly packet. Selecting a different tab must have no effect on what an unattended build produces. Earlier projects have one job file that can already contain several profiles.

## Decision

Retain the original job as the default. When adding a second file, record the default explicitly in the project. Opening a document selects an editor target only. Bind an output operation to the file, profile, container and design revision. Validate ownership and reject ambiguity. Release records must identify the file that owns the chosen profile.

Keep each job’s profiles together inside that file. Save As moves the registration while retaining the prior file on disk. A detached copy retains its identity and cannot also be attached as an independent job under a new name. Keep unavailable registrations visible and require explicit repair. Never generate using substituted defaults.

Store accepted report templates as declarative snapshots with the job. A local file can provide a new snapshot through explicit selection. The snapshot fixes presentation while current project and variant data supply the rows. No external workbook application, network or template path is needed to repeat the output.

## Consequences

Single-file projects need no migration on open. A job with a missing sibling can still generate its own independent output when its own inputs are valid. A release that depends on unavailable data must wait for repair. A changed template file has no effect on an existing project until someone reviews and saves the replacement.

If two explicit profiles claim the same ID, neither file can prove ownership. Block both and show the conflict on the project rows. A legacy implicit profile derives its identity from its own registered document. Confirm the revision and path of every file a repair reactivates. A stored minimum revision guards against an old copy returning to a registered path. A registration without history cannot establish that an otherwise valid file has the latest contents.
