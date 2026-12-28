# 0203 · Keep local revision review independent of the current editor

2026-12-27 · Accepted · [M11](../specs/016-m11.md) · [Verification](../verification/016-m11.md)

## Context

A reviewer can have a pending design change while comparing two older revisions. Working files, local saves and commits can contain different content under the same name. A comment about a designator can become misleading after annotation or replacement.

## Decision

Treat inspected content as read-only and identify the origin on each side. Preserve the selected pair across navigation only while its identity remains valid. Keep restoration explicit. Require review and recovery of each affected input before destructive resolution of a local Git conflict.

Let local reviewers exchange a reference to a historical object with its project, document, source and object identity. Resolve it using locally available history. Distinguish the original object from any current counterpart. Report missing history and replaced objects explicitly. Never substitute an object merely because it has the same name or location.

## Consequences

A recipient must have access to the referenced history. A save local to one machine may be unavailable on another. Local reference exchange does not synchronize discussion threads, assignment or resolution. Managed collaboration remains in the parity inventory.
