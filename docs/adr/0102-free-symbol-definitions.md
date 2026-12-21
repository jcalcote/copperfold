# 0102 · Carry schematic definitions with independent placements

Accepted 2026-12-21 · [E5–6](../specs/retro-02-free-parts.md) · [native files](../specs/native-files.md)

The SCH Library Place command can create a sheet while no project is open. A project contains a symbol library, but an independent sheet would lose the meaning of its placed pins if its source disappeared. A name or UUID alone cannot distinguish two edited copies of the same library.

Include a bounded, integrity-checked definition for each used symbol in the native free sheet. Store the source library ID and display name for inspection. Resolve each occurrence by stable ID and check the definition against the existing content before reuse. Preserve explicit terminal identities, shared pin semantics and multipart ownership. Definitions belong to the document's history. A save after removing the final use omits the definition. Repeated placement reuses it.

The embedded data provides schematic geometry and electrical meaning. Physical models require separate resolution. Never guess a footprint from the active project, a name or a matching source ID. Placement in an owning project continues to use the session library. A free source cannot insert a foreign definition into a loaded project by activating it. Project membership transfer must resolve every dependency before publication.
