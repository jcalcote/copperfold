# 0204 · Reconstruct local deliveries from fixed inputs

2026-12-27 · Accepted · [Contract](../specs/016-m12.md) · [Review](../verification/016-m12.md)

## Context

One project can have many independently saved output jobs, repeated job names and multiple populations. Neither filenames nor a session's last dialog settings are sufficient to identify which combination generated a delivery.

## Decision

Retain portable generation choices and stable source identity in the inventory. Record enabled assignments by profile and document, effective population, saved check scope and copied files. A recipient supplies a fresh destination and archive choice. Inspection must never execute instructions supplied by an archive.

Separate execution evidence from deterministic content. Delivery mode, absolute path, bypass and operation fingerprint belong to the execution report. Compare the actual extracted files, with Git provenance differences isolated when replaying detached sources. Verify saved inputs again at publication on both routes.

## Consequences

A successful release may include unconfigured checks. Name them. A requested incomplete check cannot pass. The supported batch policy remains shared across jobs until DC-527. The receipt identifies what was produced. It does not authenticate the sender or certify the design.
