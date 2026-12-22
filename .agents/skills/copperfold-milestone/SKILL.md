---
name: copperfold-milestone
description: Plan, execute or resume Copperfold feature milestones with an independent Altium design review before coding and an independent implementation review against the accepted specification. Use for authorized milestone work, including the 0.10.0 trial. Skip routine fixes, release publishing and roadmap questions.
---

# Copperfold milestone

Work from the repository root. Read [project instructions](../../../AGENTS.md), the [reference boundary](../../../docs/specs/reference-provenance.md) and the relevant release plan, specifications, parity IDs and workflow matrix. If assigned a single role, perform only that role and return evidence to the architect. Do not recursively delegate.

## Establish the assignment

The primary agent is the architect. Identify the authorized milestone or range and stopping point. A request to specify or review ends at that stage. A release number alone does not authorize shipping. For a planning or audit milestone, review the requested deliverable without inventing a software feature.

Use a section per milestone in the release plan. Record its ID, scope, stage, spec path and revision, evidence path, baseline commit, outstanding findings and next action. Reuse existing records. On resume inspect the working tree and compare the current spec and implementation with the recorded revisions. Preserve unrelated work. Reopen affected checks after changes. Never infer acceptance from a commit alone.

For each feature use three distinct fresh subagents with no inherited conversation (`fork_turns="none"` where available). Assign one role per agent. Supply the repository root, applicable instructions, milestone ID, scoped paths, inputs and expected return. Keep reviewers read-only on tracked files. The architect records their findings. On resume, replace unavailable agents with fresh agents in the same roles. Give replacements the pinned inputs, prior findings and reproduction steps for their stage. Require a replacement reviewer to reproduce the relevant checks before signing off. If independent review is unavailable, mark the gate outstanding and continue only independent preparation.

## Run one feature at a time

1. **Architect drafts the specification.** Read the relevant public Altium chapter, child pages, tutorials, screenshots, properties, shortcuts and preferences. Audit existing behavior before extending it. Use [specification template](assets/specification.md) in docs/specs or extend the relevant spec. Map documented capabilities to stable IDs and dated sources. Include expected results and interactions before testing. Use public material and project-owned fixtures. Keep private files out of the repository.
2. **Design reviewer challenges coverage.** Send the draft and task, without the author's conclusions. Ask the reviewer to independently enumerate the public documentation and compare it in both directions with the requirements. Find missed capabilities, conflicting sources, weak acceptance checks, hidden assumptions, unnecessary departures and changes that would obstruct future parity. Require dated links, affected IDs, severity and a concrete counterexample or missing test. Return a verdict and list unexamined areas. No code changes.
3. **Architect settles the design.** Check findings against public sources. Track both reviews using the [review record](assets/review.md) in docs/verification. Resolve each finding below and send amendments back for independent recheck. Record the accepted revision using a commit or a content hash such as `git hash-object docs/specs/<file>.md`. Hand off only after the review is complete and no blocking design questions remain.
4. **Implementer builds the accepted scope.** Supply the pinned contract, baseline, fixture paths and acceptance scenarios. Give this agent sole implementation ownership, including tests and supporting docs. Require a changed-path list, commands, evidence, gaps and questions. Preserve existing edits. Leave commits to the architect. During implementation and review, the architect may research and draft the next authorized spec in separate files. Keep shared plan and inventory edits with the architect. After the current feature is accepted and committed, reconcile the next draft with the new baseline before starting its independent design review.
5. **Implementation reviewer challenges correctness.** Give a different fresh agent the accepted contract, base revision, working diff including new files, build instructions and disposable fixtures. Withhold the implementer's narrative. The contract is authoritative. Independently run adversarial checks and inspect code and tests. Try alternate entry paths, follow-on edits, cancellation, broken references, stale state, persistence, misleading success and incorrect outputs. Distinguish inspected code from exercised behavior. Return reproducible findings by requirement ID, evidence and untested paths. Route suspected contract defects to the architect.
6. **Correct and retest.** Return implementation findings to the implementer. Have the implementation reviewer independently repeat the failed scenario and affected regressions. Reuse the same agents for corrections within this milestone when available. If the contract must change, pause affected code, reopen design review for the change, pin the amended contract and repeat affected implementation checks. Never relax a requirement merely to pass a test.
   Include both X11 and native Wayland in Linux desktop evidence. Follow [Linux desktop acceptance](../../../docs/verification/linux-desktop.md) for grouped smoke and affected gesture checks. Record any missing backend as unverified.

7. **Architect accepts and commits.** Verify the integrated result on a disposable fixture and follow the documented tutorial. Record design and interaction outcomes separately under the same IDs. Run the pinned formatting, locked workspace build and tests, all-target Clippy with warnings denied and relevant domain checks. Apply PCB import checks where applicable. Update specs, ADRs as needed, matrix, parity inventory and plan. Inspect the staged diff, commit the verified workflow locally and proceed to the next authorized milestone. Do not start the next implementation before acceptance.

## Verify visual conformance throughout desktop work

For every visible workflow, treat visual conformance as a separate acceptance criterion. Include it in both independent reviews and final verification. Mark nonvisual work inapplicable with a reason.

1. Before design review identify the relevant public Altium screenshots and, where useful, public tutorial frames. Record URLs, dates, timestamps, visible editor and state. Distinguish desktop, Workspace browser, OS dialogs and presenter material. Use full-resolution evidence for small controls. Keep ambiguous details provisional. Respect the reference boundary and keep outside screenshots out of the repository.
2. Specify the expected layout and hierarchy, icons, typography, spacing, selection and focus, feedback and recovery before implementation. Name intentional differences. Design review checks for missing visual states even when commands already exist.
3. On a disposable fixture reproduce comparable states, including narrow or scaled windows, empty and populated content, and affected intermediate gestures. Inspect Copperfold captures alongside references at readable scale. Record platform, build, dimensions, scaling, steps, observed differences and evidence location. Use stable automated rendering or screenshot checks where practical. Avoid fragile exact comparisons across font or GPU stacks.
4. Implementation review independently challenges visible results. Fix and replay material discrepancies, or document their impact and named deferral. Functional success cannot establish visual conformance. Preserve the fixture and repeatable checks for later changes.

## Keep retrospective implementation within the original workflow

For release audits, pin each original user task, its starting state, intended result and normal follow-on edit from the tag before reviewing. Independently inventory the full relevant Altium references. Preserve the design and implementation review gates and the [retrospective review policy](../../../docs/plans/retrospective.md#scope-of-retrospective-fixes).

- Fix defects and omissions that prevent completing, verifying, revising or safely recovering the original task. Include missing ordinary entry paths and interaction details even if no tagged code implements them. Follow current dependencies far enough to protect later work.
- When a discovery enables a separate user goal, record its evidence, impact, owning release or named future milestone, and a concrete acceptance check. Assign or reuse a stable DC ID in the [deferred capabilities register](../../../docs/plans/deferred-capabilities.md) in the same commit. Link the ID in the review. Do not expand the current implementation or require another child review solely for that discovery. At the owner release, check whether it belonged to that tag before scheduling implementation.
- Record the classification in design review. Keep related fixes together, reopen scope only for evidence that affects the original task, and reconcile every finding at release exit. A deferred capability earns no verification credit.

## Batch fixes and verification within each workflow

- Collect related review findings into one correction pass. Keep each finding and its regression case individually traceable. Report a blocker early if it prevents further review or risks data loss.
- During implementation and correction, run focused tests for changed behavior. Build the desktop once per batch when needed for interaction checks. Share the binary and its source revision across roles. The reviewer still performs independent exercises on separate fixtures. Coordinate Cargo jobs to avoid competing for the same target directory.
- The architect owns one full acceptance run under step 7 after independent retest of the combined candidate. Do not run the workspace suite for each finding or repeat it in each role. Record the candidate hash, results and logs once. On resume reuse matching evidence.
- If code changes after acceptance testing, repeat affected reviews and focused checks, then run full gates once on the revised batch. For a transient failure with unchanged inputs retry the failed check. For documentation-only edits validate affected docs and links. Keep separate milestones serial and preserve both review gates.

## Resolve findings

Keep the original finding and its history. Classify blocking risks (including data loss or false engineering results), major workflow gaps and minor defects. For each record one final disposition:

- **Fixed** with independent retest or design recheck evidence.
- **Rejected** with source or reproducible evidence and rationale.
- **Deliberately deferred** with user impact, rationale, named future milestone and linked inventory or matrix gap.

Unresolved findings remain open. A deferral cannot satisfy a required acceptance check. Consult the author only on material scope or product decisions the references cannot settle. The architect owns disposition and final acceptance. Neither author nor implementer may supply their own independent approval.
