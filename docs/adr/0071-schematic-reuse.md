# 0071 · Separate source identity, physical instances and independent copies

Accepted 2026-12-18 · [Workflow specification](../specs/schematic-reuse.md)

A shared child revision must preserve physical PCB associations. A pasted circuit needs independent drawing identities. A sheet template must leave destination identity intact.

- Keep the canonical occurrence and existing one-level instance keys. Derive each additional nested scope from its parent scope and stable sheet-symbol ID. Reject expansions above 4096 additional sheets. Renaming a channel changes presentation without changing its scope.
- Reuse bus geometry for scalar signal harnesses with an inline typed declaration. Keeping the full declaration at boundaries avoids a separate definition file. Mismatched declarations fail validation. A future connector editor must preserve these member identities.
- Copy portable snippets with their referenced library definitions. Reject conflicting definitions before committing any destination edit. Placing a copy establishes no ongoing update relationship.
- Persist decorative shapes in optional sheet field 25, beside notes in field 24. Exclude drawings from electrical hit testing. Templates carry only page settings and are copied on application.

The implementation choices and limits are Copperfold's. See the [reference review](../plans/0.8.0.md) for the corresponding public workflows.
