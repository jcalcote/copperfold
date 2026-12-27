# 0192 · Activate a verified application after successful startup

2026-12-26 · [Desktop updates](../specs/014-m13a.md) · [Review](../verification/014-m13a.md) · [Operator procedure](../releases/installation.md)

## Context

A designer may have projects beside an extracted application and may use the same installation from the desktop, a shell and MCP clients. Replacing an archive in place risks those files and makes recovery from a failed download difficult. Separate shortcuts pointing into versioned directories can disagree about which executable runs.

## Decision

Keep the first portable archive usable. Offer installation and updates from Copperfold with a per-user stable entry that reads one current record. The stable executable delegates to the selected application. There is no additional launcher UI or resident service. A manual portable shortcut keeps its original target.

Use an owner-signed manifest to bind a release archive to the project, version, platform, byte length and digest. Compile only the public verification key into release builds. Preserve platform checks. Isolate signed rehearsals in a separate build profile and prevent their distribution. Treat release descriptions as display text.

Stage the complete bundle separately. Check deployment conflicts, preserve normal save review and require a healthy desktop acknowledgement before committing the switch. Keep the prior version by default. Removal requires explicit confirmation and an exact unmodified inventory. Rollback changes application selection only.

## Consequences

Parallel installations consume more disk. Unreferenced directories may require manual inspection after interrupted updates. Archive replacement remains available offline. Users must back up projects and consider older file compatibility before rollback. Production releases need an offline signing step and owner-controlled key backup. Loss of the key requires manual distribution of a build with replacement trust.
