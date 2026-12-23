# Requalifying 0.9.0

[Policy](retrospective.md) · [prior exit](../verification/retro-y07-exit.md) · [release](../releases/0.9.0.md) · [delivery scope](0.9.0.md) · [original audit](draftsman-audit.md) · [register](deferred-capabilities.md).

2026-12-23. Starting at ef227e9a. 32 commits and 158 changed paths from 0eedfc6..28e802f. Current main only. 80 app, 38 crate, 31 documentation, five script and four root paths. SetDocumentation and all three added MCP tools retained. Shared commits appear under each owning task.

| ID | Tagged start, task, result and follow-on | Stage |
| --- | --- | --- |
| Z01 | 90f9cb6d, 43d6e91f, 60472f61, d11c4772, 94a7cc2d, fc2e46c6, 8728fbd1, ce65dc00, 2deb885d. Direct schematic print, ranges, scales, preview and device handoff. DC-050, DC-058 and DC-062. | ef227e9a · reviewed 8995041b · b15563a0 · I1–2 retested · next Z02 · [contract](../specs/retro-z01-print.md) · [review](../verification/retro-z01-print.md) |
| Z02 | 90f9cb6d, ce65dc00. PCB prints, layer composition, scale, holes and reflection. | 0d118387 · design approved 5f7a9458 · 054204a1 · I1–2 retested · next Z03 · [contract](../specs/retro-z02-board.md) · [review](../verification/retro-z02-board.md) |
| Z03 | 106936c8, b3654948, ce65dc00. Create, rename, copy, undo and reopen drawing documents preserving project links, history and Git. | 25c40a6e · design approved 89084991 · 61c059c1 · I1 retested · next Z04 · [contract](../specs/retro-z03-files.md) · [review](../verification/retro-z03-files.md) |
| Z04 | 90f9cb6d, eb9204ff, 1eced194, cbd20c5b. Place, title, refresh and revise source views, sections, details and captions. | cc808e5d · design approved 71967c9d · 425061e7 · I1–3 retested · next Z05 · [contract](../specs/retro-z04-views.md) · [review](../verification/retro-z04-views.md) |
| Z05 | c848f5ea, 73bf314b, 2dc80851, c4a283da, 9fee1f0c. Navigate, select, align, transform, copy and restore dependent objects. | 5159a2e1 · design approved 0334489b · e5410c58 · I1 retested · next Z06 · [contract](../specs/retro-z05-edit.md) · [review](../verification/retro-z05-edit.md) |
| Z06 | 54258023, adbd1449, f847e640, b812379c, d0a3ed83, cef35008, 718c1d85. Place and repair linked measurements and tolerances, including projected dimensions and publication. | 9b649ca2 · design approved d1ae539c · 5def11b8 · I1–5 retested · next Z07 · [contract](../specs/retro-z06-dimensions.md) · [review](../verification/retro-z06-dimensions.md) |
| Z07 | 5c0b49b3, e8cf9c8b. Draw and inspect, attach annotations, exchange graphics, embed pictures and verify outputs. | 48bf9c22 · design approved e9aa9e4a · d3135cec · I1–3 retested · next Z08 · [contract](../specs/retro-z07-graphics.md) · [review](../verification/retro-z07-graphics.md) |
| Z08 | 90f9cb6d, 9ac90921. Table content, pagination, templates, output profiles and automation. | 59427ba1 · design approved b4153af2 · 71f37c60 · I1–2 retested · next Z09 · [contract](../specs/retro-z08-publication.md) · [review](../verification/retro-z08-publication.md) |
| Z09 | 0035461b, 2deb885d, 9c3d4824, 28e802fb. Release journey, conformance, site, audit and package reconciliation. | 9b62c0ad · local contract a95fdc7d · reviewed bcf015d1 · exit passed · [contract](../specs/retro-z09-exit.md) · [review](../verification/retro-z09-exit.md) |
