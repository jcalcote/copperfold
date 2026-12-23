# Requalifying 0.7.0

[Policy](retrospective.md) · [prior exit](../verification/retro-w09-exit.md) · [release](../releases/0.7.0.md) · [delivery scope](0.7.0.md) · [register](deferred-capabilities.md).

2026-12-22. Starting at 2aa94baf. 13 commits and 77 changed paths from 08f9b40 to 324f9df. Qualify current main locally. A commit may contribute independent user tasks to several rows. Recheck the original boundaries of each earlier deferral at its row.

| ID | Tagged start, task, result and follow-on | Stage |
| --- | --- | --- |
| X01 | 9748b13b. On routed Power IO inspect a physical value by layer, override it, verify with DRC and restore inheritance. Class exclusions, DC-068 and DC-222. | 2aa94baf · reviewed db152e49 · edc2143f · I1–3 fixed · next X02 · [contract](../specs/retro-x01-width.md) · [review](../verification/retro-x01-width.md) |
| X02 | 6ee63ecb, 946b00d0. Validate schematic sources and reporting, configure pin severity, locate and repair sheet, multipart and bus errors. DC-067. | e5de0f14 · reviewed e0c02bc5 · 180a608f · I1–4 fixed · next X03 · [contract](../specs/retro-x02-sources.md) · [review](../verification/retro-x02-sources.md) |
| X03 | ca9d92c3, 946b00d0. Check board sides, physical limits, missing connections, extended pad and plane contacts and routing angles. Repair and rerun. DC-139 and DC-209. | 0992aed6 · reviewed eedc3b6a · fd1264ed · I1–5 fixed · next X04 · [contract](../specs/retro-x03-integrity.md) · [review](../verification/retro-x03-integrity.md) |
| X04 | 144477c4. Review omissions, locate and correct a violation, compare filtered Next and Previous and panel alternatives per X02, waive with reason, save, revise and revoke. DC-098, DC-100 and DC-207. | 2c038f9e · reviewed 59400a97 · e03a4820 · I1–3 fixed · next X05 · [contract](../specs/retro-x04-waivers.md) · [review](../verification/retro-x04-waivers.md) |
| X05 | bbf21efc. Set source widths, review and transfer through ECO, check route and restore. KiCad and agent paths. DC-054. | ee83f1ec · reviewed 9559eb87 · 03cfd948 · I1–2 fixed · next X06 · [contract](../specs/retro-x05-widths.md) · [review](../verification/retro-x05-widths.md) |
| X06 | 99e32e6b, 946b00d0. Set object-pair spacing, verify scopes, regions and opposing nets through interactive preview and batch repair. DC-221. | 0fd72db1 · reviewed 0cd9d880 · be9e36fe · I1–2 fixed · next X07 · [contract](../specs/retro-x06-spacing.md) · [review](../verification/retro-x06-spacing.md) |
| X07 | ca9d92c3, 946b00d0. Set fabrication checks for openings, thermal relief and escape, verify saved output after repair. DC-099 and DC-239. | b8721f65 · reviewed f7ab3573 · 0bea572c · I1–2 fixed · next X08 · [contract](../specs/retro-x07-process.md) · [review](../verification/retro-x07-process.md) |
| X08 | ca9d92c3, 946b00d0. Set branch, paired transitions and parallel exposure limits, inspect route measurements and correct topology. DC-240. | fbc0b2a3 · reviewed 5fe01a66 · 24d62d12 · I1–2 fixed · next X09 · [contract](../specs/retro-x08-signals.md) · [review](../verification/retro-x08-signals.md) |
| X09 | 64934ccd, 2cbb928f, fa6532dc, 946b00d0, d18544a4, 106e2348, 324f9dfb. Reconcile coverage controls, searchable dashboards, archive images, tutorial repair, packaging and release evidence. | Queued |
