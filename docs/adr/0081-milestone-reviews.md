# 0081. Review feature coverage before implementation and correctness afterward

Accepted for the 0.10.0 trial on 2026-12-20. Refines the independent review in [0075](0075-feature-conformance.md).

The [Draftsman review](../verification/0.9.0-draftsman.md) exposed omissions in the intended scope as well as interactions that produced incorrect results. A late review can discover both after substantial code has accumulated.

The architect writes the contract. An independent design reviewer challenges it against public Altium documentation before coding. A fresh implementer builds the accepted revision. A separate implementation reviewer can rely on that revision and independently exercise the result. A contradiction returns to the architect for source research and renewed design review. The inventory, lifecycle and tutorial checks in 0075 still apply.

A design author cannot be the only reviewer of the specification. An implementer cannot approve their own work. The [repository skill](../../.agents/skills/copperfold-milestone/SKILL.md) defines the handoffs, evidence and correction cycle. One implementation proceeds at a time. Drafting the next specification can overlap it.

At the 0.10.0 retrospective compare omissions caught before coding, reopened contracts, implementation defects, escaped regressions and review effort. Decide whether to retain or adjust the full sequence. The independence requirements survive the trial.
