# Requalifying 0.4.0

[Audit policy](retrospective.md) · [Release](../releases/0.4.0.md) · [Prior exit](../verification/retro-t12-exit.md) · [Deferrals](deferred-capabilities.md)

Baseline 472fc88. 33 commits and 149 paths from eebd17e through 13a3817. Test original tasks on current main with disposable examples. Keep the legacy project and its source unchanged. Local commits only.

| ID | Tagged workflows | Stage |
| --- | --- | --- |
| U01 | 5df2dc6. Place and edit power ports and flags, global supply connections, conversion, KiCad import, ERC and ECO. | Accepted |
| U02 | 4d278d9, 29e62cb, a1aedc6, 8764001. Independent and grouped caption movement, grid override, rotation and zoom. | Accepted |
| U03 | dabea44, d98d0ac. Group drag of connected parts, ports, sheet symbols and branches, recovery, Select All. | Accepted |
| U04 | 65aa121, dcb6d04, 27f7eeb, 24d04d9, 6458c56. Schematic styles, imported fills and colors, mixed-library normalization and outlines. | Accepted |
| U05 | 1779ebc, 90ef21d, 4d70868. Wire placement, junction editing, normalization and port transformations, preserving later bus behavior. | Accepted |
| U06 | 3579b4b, 84fabf0. Generic component sourcing, placement, mapping, verification and transfer through output. | Accepted |
| U07 | 3981e7e, 735949d, 0f4f328, 5d2d859, eaad00d, a396f5d, 995c4dd. ANSI and IEC modes, artwork, overrides and pin clearances. | Accepted |
| U08 | 54613d9, 94b7e9a, f42e05a. Pad arrays, numbering, omitted positions and editable templates. | Accepted |
| U09 | 864c1d5, 2184e79, 9a06917. Package wizard families, clipped silk, assembly, courtyard and generated presets. DC-017. | Accepted |
| U10 | 3875014, 0b2a5c5, 13a3817. Generic RC tutorial, offline atlas, preset links, release package, upgrade and reconciliation. | Accepted |

## U01 · Supply connections

Baseline 472fc88. [Contract](../specs/retro-u01-power.md) · [Evidence](../verification/retro-u01-power.md). Design returned af51012a, approved de3f70f1 after D1–5. Accepted 1f47a7c9 after P2 and P5 corrections. Proceed to U02.

## U02 · Caption editing

Baseline 209f4a4. [Contract](../specs/retro-u02-captions.md) · [Evidence](../verification/retro-u02-captions.md). Design returned b2c72224 and approved 0bb8ee93 after D1–6. Accepted 3e13a755 after three corrections and independent retest. Proceed to U03.

## U03 · Connected schematic sections

Baseline 6a47131. [Contract](../specs/retro-u03-connected.md) · [Evidence](../verification/retro-u03-connected.md). Design returned efda871c and approved 4f71a02e after D1–5. Accepted 14766b08 after G2, G4 and G5 corrections and retest. Proceed to U04.

## U04 · Schematic appearance

Baseline 2f7d3cf. [Contract](../specs/retro-u04-styles.md) · [Evidence](../verification/retro-u04-styles.md). Design returned 048a1b1f and approved d6afa492 after D1–5. Accepted dff0a81e after corrections and mixed background retest. Proceed to U05.

## U05 · Wire spans and port direction

Baseline 7a2ea1c. [Contract](../specs/retro-u05-wires.md) · [Evidence](../verification/retro-u05-wires.md). Design returned 0b7fcf31 and approved 7a2a842c after D1–6. Accepted ecc05b28 after bus safety, rotation and stable sheet checks. Proceed to U06.

## U06 · Generic components

Baseline 9496d4f. [Contract](../specs/retro-u06-generics.md) · [Evidence](../verification/retro-u06-generics.md). Design returned 55a58622 and approved 2e64b607 after D1–6. Accepted cc72bc75 after corrections for engineering units, catalog placement and restored review. Proceed to U07.

## U07 · Display modes and symbol artwork

Baseline 10e6a55. [Contract](../specs/retro-u07-artwork.md) · [Evidence](../verification/retro-u07-artwork.md). Design returned 0f3f73a3, approved 45a5b301 after D1–6. Accepted 596b2362 after origin, style, comment and catalog fixes. Proceed to U08.

## U08 · Pad arrays

Baseline a5c76e4. [Contract](../specs/retro-u08-arrays.md) · [Evidence](../verification/retro-u08-arrays.md). Design returned d58277fd, approved 6b6e621f after D1–5. Returned bf06407f for linked save and inactive input checks. Accepted 1b8d13ea. Proceed to U09.

## U09 · Package guides and artwork

Baseline e3618b4. [Contract](../specs/retro-u09-guides.md) · [Evidence](../verification/retro-u09-guides.md). Returned 5b7da351, approved faaac27f after D1–5. Returned 8a397174 for physical identity and rounded Atlas geometry. Accepted bebaede3. Proceed to U10.

## U10 · Offline atlas and release reconciliation

Baseline 53b019d. [Contract](../specs/retro-u10-exit.md) 83124e1d · [Evidence](../verification/retro-u10-exit.md). Copperfold-specific implementation review approved without material findings. Local archive rehearsal passed. Continue with 0.5.0.
