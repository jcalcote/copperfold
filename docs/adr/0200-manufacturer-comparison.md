# 0200 · Compare manufacturer rule sets independently of online routing

2026-12-27 · Accepted · [M7](../specs/016-m07.md) · [Review](../verification/016-m07.md)

## Context

A preferred vendor can require a wider trace than the one permitted by a higher priority rule. Promoting that vendor rule would also change interactive routing. A forced comparison should show the discrepancy while leaving the user's design intent intact.

## Decision

Keep one global priority order and stable user set membership on the PCB. Resolve each explicit width bound using existing Copperfold precedence. A forced batch check first performs ordinary validation, then checks each requested set independently. Preserve the owner of each bound, distinguish findings by set and reject incomplete required coverage. Keep fabrication floors protected. Project source constraint sets continue to control inheritance through ECO independently of board comparison groups.

Board health checks structural readiness separately from DRC. Hidden checks or stale displayed counts cannot grant permission to emit unsafe copper. Inspect the current output source, including on unattended paths.

## Consequences

One track can carry both a normal violation and a separately actionable manufacturer finding. Replacing an identity requires fresh review. The first supported portable group contains single-ended width rules. DC-521 and DC-522 cover the wider rule and integrity inventories.
