# 0144 · Compare the applied batch with the reviewed geometry

2026-12-22 · Extends [0056](0056-batch-routing.md) · [V15 and public references](../specs/retro-v15-batch.md).

Legal copper can differ from the copper the designer approved. A fresh search on Apply can also produce a different result. Retain an internal copy of the accepted moves, proposals and rendered conductors. Build the apply command only from an unchanged review. Check board identity and revision before replay, then compare the resulting conductors including layers, spans, drill sizes and net ownership. Allow fresh object UUIDs. A checksum binds the serialized review fields together across the trusted local session transport. It detects inconsistent edits. It does not authenticate a sender. Roll back the whole edit on mismatch. Existing session revision checks remain mandatory. This adds transient memory during review. Native project files carry no job state.

Keep designer-approved partial application and protection of all existing copper. Stop preserves the last validated work for review. Reset discards speculative changes and returns to configuration. A placement-only review may move components without adding copper. A demand analysis alone has nothing to apply.

For routing by component class, offer named placement groups with explicit labeling. Membership comes from the project. A room or whichever items happen to be selected cannot silently define a class. Independent class authoring and additional strategy presets are tracked in [DC-243 and DC-244](../plans/deferred-capabilities.md).
