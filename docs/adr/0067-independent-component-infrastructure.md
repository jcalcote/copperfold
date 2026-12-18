# 0067 · Preserve the engineering model across independent services

Accepted 2026-12-18 · Permanent design principle

Follow Altium’s engineering domain model and user workflows wherever practical. Substitute independent infrastructure for proprietary services while preserving the relationships, terminology and interactions that Altium users expect.

The inability to use a particular service is a reason to change the adapter. It does not justify collapsing separate engineering concepts. Record the corresponding Altium workflow, the reason for any necessary difference, the user-visible effect and how a future adapter could remove the difference. Provider availability and credentials must never determine whether an existing design opens.

For [component management](../specs/component-management.md), separate design requirements, reusable model revisions, approved manufacturer choices, project manufacturer links, supplier offers and assembly variants. Store engineering evidence locally. A supplier SKU cannot be a design identity. A stock refresh cannot change copper or approve a substitute. Replacing an incompatible part remains an engineering edit reviewed through ECO. Explicitly retain prior projects and their single-source BOM behavior until a new association is made.
