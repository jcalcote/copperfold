# Native project files and recovery: first slice

**Status:** Proposed contract  
**Scope:** Independently defined native files for the Altium Designer clone. These files do not claim Altium byte compatibility.

Altium uses a text project file that references separate binary design documents, and its Save command distinguishes the project file from those documents. This contract follows that visible file organization and the accepted CFB choice while defining project-owned bytes. [Altium project creation](https://www.altium.com/documentation/altium-designer/tutorial/creating-project-schematic-document) · [Altium saving](https://www.altium.com/documentation/altium-designer/saving-projects-documents)

## Directory and names

[N1](011-names.md) lists all native extensions and [ADR 0152](../adr/0152-native-names.md) explains compatibility. Older eda-prefixed filenames remain valid. Save keeps their paths unchanged.

The reference project lives in one directory. Starting with 0.11.0, new files use `*.cfproj` (manifest), `*.cfsch` (schematic), `*.cfpcb` (board), `*.cfschlib` (symbols), `*.cfpcblib` (footprints), and `*.cfoutjob` (output settings). Paths in the manifest are relative to its directory, use `/` as separator, and may not escape through `..` or a symlink. The working directory also contains `.eda/history/` and, during grouped saves, `.eda/save-all.intent`. These are local recovery files, not design documents. A project may move as a directory without rewriting references.

## Intentional absence and first publication

[PRJ-001 R01c](retro-01-empty.md), 2026-12-21. A partial project declares the ordered subset of missing roles in the versioned extension below. This example describes an empty project.

```ini
[extension.copperfold_membership]
absent = "Schematic,Pcb,SymbolLibrary,FootprintLibrary,OutputJob"
version = 1
```

A schematic or PCB requires both linked libraries. Loading checks the exact declaration against the references and opens every listed document. The last addition removes the extension. An undeclared missing role, missing listed file or missing root among child files fails loading. Complete projects retain the original representation.

First-save destinations are new files in the project directory or existing ordinary subdirectories. The owner preflights the group, persists `.eda/save-all.intent`, installs synced new files with exclusive hard links and replaces the manifest last. A filesystem without hard-link support fails the save. Existing named edits retain their usual individual replacements. Before manifest publication an ordinary error removes only new files whose identities and contents still match this operation. Changed files and ambiguous partial saves remain for inspection. After interruption, inspect the paths with `copperfold recover inspect <manifest>` and reconstruct the verified prior membership using `copperfold recover prior-copy <manifest> <new-directory>`. Keep the original directory for comparison. An intent with every target verified can reopen normally.

## Text manifest, version 1

UTF-8 without BOM, LF on write, comments beginning `#`, blank lines, case-sensitive keys, and `[section]` headers. Each non-comment assignment is `key = value`; values are JSON string literals (including their quotes and escapes) or decimal unsigned integers. Duplicate sections/keys, unknown required keys, invalid UTF-8, and invalid escapes are errors. Writers order sections and keys lexically and end with one newline. Readers may accept CRLF and any section order; comments are not semantically preserved. The manifest format is INI-shaped but its value syntax is defined here to avoid ambiguous path and string escaping.

```ini
[project]
format_version = 1
id = "00000000-0000-0000-0000-000000000001"
name = "Power IO"
document_revision = 0

[document.00000000-0000-0000-0000-000000000101]
kind = "schematic"
path = "power_io.cfsch"
format_version = 1

[document.00000000-0000-0000-0000-000000000102]
kind = "pcb"
path = "power_io.cfpcb"
format_version = 1
```

The actual fixture uses generated persistent UUIDs, not the illustration IDs. Required project keys are `format_version`, `id`, `name`, and `document_revision`. Required document keys are `kind`, `path`, and `format_version`. The manifest's `document_revision` is its persisted document revision; it increments when project settings or document references change, not when another document is saved. Allowed first-slice kinds are `schematic`, `pcb`, `symbol_library`, `footprint_library`, and `output_job`; one kind may appear more than once except PCB, which is unique in the first slice. Project-level constraint entries use `[constraint.<uuid>]` with required `rule_id`, `scope_kind`, `scope_id`, `value`, and `unit` keys; supported rules and legal units are defined in [rules.md](rules.md). An unknown section whose name starts `extension.` is preserved as raw key/value text when the manifest is rewritten; any other unknown section is `UnsupportedManifestSection`. A newer `format_version` opens read-only with `UnsupportedVersion`; it is never rewritten by an older application.

### Supporting files and Projects order · 2026-12-21

[PRJ-001 / PRJ-005 R02b4](retro-02-membership.md) adds optional version 1 sections. Each `[attachment.<uuid>]` has one required `path` string relative to the manifest. The UUID identifies the local membership. There is no absolute source path, native role or content revision. Missing attachment files remain listed. Legacy readers that cannot preserve these sections reject the project.

`[panel]` has an `order` string containing a JSON array of member UUIDs in display order. Read each category as the corresponding subsequence, with unlisted members following in existing order. Duplicate and unknown entries are invalid. With no section the old order applies. Drawing order, primary sheet and hierarchy references are independent.

```ini
[attachment.00000000-0000-0000-0000-000000000301]
path = "Reference/Notes.txt"

[panel]
order = "[\"00000000-0000-0000-0000-000000000301\"]"
```

Attachment transactions require a clean project. Review uses file identity, modification time and SHA-256 with a 256 MiB per-file limit. The owner stages independent copies or deletion backups under `.eda/membership` and publishes the manifest last with normal project history. Copy and Delete require exclusive hard links on the project volume. Exclude leaves the existing file untouched. The local intent records prior and target manifest hashes, relative names, operation direction and staged content hashes. Under the project lock on restart, the owner completes publication for a matching target or rolls back for a matching prior. Recovery checks file identity before removing a published name. Preserve the project and `.eda/membership` for inspection on conflicting bytes or paths. Resolve the conflict before reopening. No viewer runs on load.

### Local design parameters · 2026-12-20

[PRJ-001 R01b](retro-01-options.md) reserves the optional section `[extension.copperfold.parameters]`. Its only key `rows` holds a JSON string containing an ordered JSON array of objects with string fields `name` and `value`. Keeping both fields in the payload allows quotes and equals signs in names. A missing section means no parameters. Removing the last parameter removes this section. Unrelated extension sections survive edits.

```ini
[extension.copperfold.parameters]
rows = "[{\"name\":\"Designer\",\"value\":\"Alex\"}]"
```

Both fields allow at most 255 Unicode scalar values and exclude control characters. Names must be nonempty, without outer whitespace, and unique after Unicode lowercasing. Values may be empty. Reading and writing both validate the complete list. Schematic page fields retain their source text, including whole-field expressions such as `=Designer`. The canvas and published page resolve one level in title, number, revision and drawn-by using the same lowercase comparison. Missing matches display the expression.

## CFB document container, version 1

Integrity entries identify streams by their full path relative to the CFB root. Copperfold uses `/` between storage names on every platform, including Windows. For example, `Pins/Data` and `Pads/Data` identify distinct streams. An unlisted stream fails validation even when its leaf name matches a listed stream.

Schematic, PCB, and library documents are CFB/OLE compound files. The first bytes of the file are the standard CFB signature; the following are **our** streams and record schema, not Altium's bytes. Names mirror Altium's main schematic record stream and PCB object-kind grouping. All integer fields below are little-endian. All UUIDs are 16 bytes in network byte order. No native object coordinate is stored as a float. [Altium SDK schematic sample](https://docs.developer.altium.com/ad-sdk-docs/samples/SaveSchDocToAscii/) · [KiCad Altium format reference](https://dev-docs.kicad.org/en/import-formats/altium/index.html)

| Document kind | Required streams |
| --- | --- |
| Schematic | `FileHeader`, `Main`, `Integrity`; optional `Embedded/<uuid>` for first-slice embedded resources. |
| PCB | `FileHeader`, `Board/Header`, `Board/Data`, `Components/Header`, `Components/Data`, `Pads/Header`, `Pads/Data`, `Nets/Header`, `Nets/Data`, `Tracks/Header`, `Tracks/Data`, `Vias/Header`, `Vias/Data`, `Rules/Header`, `Rules/Data`, `Graphics/Header`, `Graphics/Data`, `Integrity`. |
| Symbol library | `FileHeader`, `Symbols/Header`, `Symbols/Data`, `Pins/Header`, `Pins/Data`, `Graphics/Header`, `Graphics/Data`, `Integrity`. |
| Footprint library | `FileHeader`, `Footprints/Header`, `Footprints/Data`, `Pads/Header`, `Pads/Data`, `Graphics/Header`, `Graphics/Data`, `Integrity`. |

`FileHeader` is exactly: ASCII `E2D1` (4 bytes); document kind `u8` (`1` schematic, `2` PCB, `3` symbol library, `4` footprint library); major version `u16=1`; minor version `u16=0`; document UUID (16 bytes); document revision `u64`; total record count across all data streams `u32`; three zero reserved bytes. Total: 40 bytes. Any nonzero reserved byte is `UnsupportedHeader`. A document kind must agree with its manifest entry. `Main` and each `*/Data` stream contain concatenated records, without padding. Each `*/Header` stream is `record_count: u32`, `data_length: u64`, and SHA-256 of its `Data` stream (32 bytes), totaling 44 bytes. `Integrity` lists every other stream in sorted path order as `name_length: u16`, UTF-8 name, `byte_length: u64`, SHA-256 (32 bytes); it is regenerated on save. Missing, duplicate, or hash-mismatched required streams fail load with the stream path.

Each record is `tag: u16`, `flags: u16`, `object_uuid: 16 bytes`, `payload_length: u32`, followed by that many payload bytes. Flag bit 0 means the record is required for interpretation; all other bits are zero in v1. Payloads are ordered TLV fields: `field_id: u16`, `wire_type: u8`, `flags: u8`, `byte_length: u32`, then bytes. Field flag bit 0 means required. Duplicate field IDs in one record are invalid. Known wire types are `1` bool (one byte, 0/1), `2` u64, `3` i64, `4` UUID, `5` UTF-8 text, `6` u16 enum, `7` UUID list (`u32` count then UUIDs), `8` point list (`u32` count then pairs of i64), and `9` raw bytes. A wrong length or wire type is `MalformedField`. Unknown required fields or record tags are `UnsupportedRecord`; unknown optional fields in a known record and optional record tags are retained byte-for-byte. If an edit would invalidate an opaque record's referenced context, save fails as `UnsafeUnknownRecord` instead of silently dropping it. The text export lists each record and known field in stream order; unknown fields appear as hex bytes.

### Record tags and required fields

The authoritative meaning of each tag is in [domain.md](domain.md). Field IDs below are stable within v1; optional display fields are permitted but must be defined in a release migration before shipping.

| Tag | Stream | Required fields (`field_id: type`) |
| --- | --- | --- |
| 1 Sheet | Schematic `Main` | `1: name text`, `2: width i64`, `3: height i64`; optional `4: snap grid i64`, `5: visible grid bool` and page style fields 6–18, optional `21: physical wire UUID to RGB map` on root |
| 2 Component | Schematic `Main` | `1: symbol UUID`, `2: x i64`, `3: y i64`, `4: rotation u16`, `5: designator text`, `6: value text`, `8: sheet UUID`; optional `7: footprint UUID`, field 11 component options include optional `local_colors` |
| 3 Wire | Schematic `Main` | `1: vertices point list`, `2: sheet UUID`, optional `3: RGB` |
| 4 Junction | Schematic `Main` | `1: x i64`, `2: y i64`, `3: sheet UUID` |
| 5 Net label | Schematic `Main` | `1: name text`, `2: x i64`, `3: y i64`, `4: sheet UUID`, optional `7: RGB` including power ports |
| 6 Pin binding | Schematic `Main` | `1: component UUID`, `2: symbol_pin UUID`, `3: footprint_pad UUID` |
| 20 Symbol | Symbol library `Symbols/Data` | `1: name text`. Imported symbols also carry fields 2–6 together: provider text, device key text, source revision text, designator prefix text and default footprint UUID. Optional field 7 is an ordered UUID list of compatible alternative footprints, field 8 stores the STEP model and field 9 stores the pin-name inset in native units. Field 15 stores an ordered UTF-8 JSON array of body text annotations (string, local anchor, height, clockwise rotation and horizontal/vertical justification). Styled annotations use field 16 instead, adding UTF-8 byte spans for script position and overbars, plus annotation-wide bold and italic. If both fields are absent the annotation array is empty. |
| 23 Catalog part | Symbol library `Symbols/Data` | Field 1 is a UTF-8 JSON record with UUID, symbol and footprint IDs, manufacturer and MPN, milliohms, tolerance in ppm, rated milliwatts, mounting style, package, supplier, selected order code, packing and source. Schematic component options (field 11) carry the optional `catalog_part` UUID. Older designs default to an empty catalog. |
| 21 Pin | Symbol library `Pins/Data` | `1: symbol UUID`, `2: number text`, `3: name text`, `4: electrical_type enum`, `5: x i64`, `6: y i64`, `7: required bool`; optional `8: hidden bool` (default false), `9: inversion bubble JSON text` (local center and radius in native units) |
| 22 Symbol graphic | Symbol library `Graphics/Data` | `1: symbol UUID`, `2: primitive enum (1 polyline, 2 convex filled polygon, 3 concave filled polygon)`, `3: local point list`, `4: stroke width in native units`, optional `5: SymbolInk` |
| 30 Footprint | Footprint library `Footprints/Data` | `1: name text`. Optional field 7 holds JSON footprint details, including the [physical package recipe, terminals and envelope](../adr/0063-physical-package-recipes.md) when present. Omission preserves pre-P1 footprints. |
| 31 Footprint pad | Footprint library `Pads/Data` | `1: footprint UUID`, `2: number text`, `3: x i64`, `4: y i64`, `5: width i64`, `6: height i64`, `7: drill i64`, `8: layer_mask u64`, `9: shape enum`; optional `10: mask expansion i64`, `11: corner radius i64`, `12: process apertures JSON text`, `13: footprint-only bool` (default false) |
| 32 Footprint graphic | Footprint library `Graphics/Data` | `1: footprint UUID`, `2: stroke width i64`, `3: local point list` |
| 40 Board | PCB `Board/Data` | `1: outline point list`, `2: stack enum`, `3: pour plan` (required UTF-8 JSON bytes when present, wire type 5). Omit the empty plan. Use field 8 for patterned plans and field 15 for any plan with local voids, fixed spoke angle, component relief or surface overrides, including patterned plans. Field 16 takes precedence for plans with any [KiCad thermal transfer](cm5-c8.md) polygon (`kicad_thermals`, absent means false). Subsequent fields 20, 25 and 30 share the same exclusion rule. See [current precedence](#native-hatched-connections--2026-12-27). See [ADR 0053](../adr/0053-plane-copper.md). Store polygons, native lengths, dead area in squared native units and optional imported rules. Rebuild contours at use. Optional booleans 4 and 5 default to false and control top and bottom tenting for new vias. |
| 48 Round non-plated mounting hole | PCB `Board/Data` | `1: x i64`, `2: y i64`, `3: positive drill diameter i64`, all in native units. Each required record has a persistent hole ID. Zero records represents a board without mounting holes. Optional booleans 4 and 5 open the top and bottom mask respectively. Absent fields mean closed. |
| 41 PCB component | PCB `Components/Data` | `1: source_component UUID`, `2: footprint UUID`, `3: x i64`, `4: y i64`, `5: whole degrees u16` or `21: microdegrees i64`, `6: side enum`, `7: designator text`. See placed component extensions below. |
| 42 PCB pad | PCB `Pads/Data` | `1: pcb_component UUID`, `2: footprint_pad UUID`, `3: number text`; optional `4: net UUID` for a connected pad |
| 43 PCB net | PCB `Nets/Data` | `1: name text`, `2: member_pads UUID list`, optional `3: RGB`, optional `4: preserve loops boolean` (absent means false, [ADR 0039](../adr/0039-pcb-loop-removal.md)) |
| 44 Track | PCB `Tracks/Data` | `1: net UUID`, `2: layer enum`, `3: width i64`, `4: vertices point list`, `5: locked bool (omit false)` |
| 45 Via | PCB `Vias/Data` | `1: net UUID`, `2: x i64`, `3: y i64`, `4: diameter i64`, `5: drill i64`, `6: layer_mask u64`, `7–8: tenting`, `9–12: testpoint flags`, `13: locked bool (omit false)` |
| 46 PCB graphic | PCB `Graphics/Data` | `1: layer enum`, `2: primitive enum`, `3: geometry raw bytes` |
| 47 Applied PCB constraint | PCB `Rules/Data` | `1: rule ID text`, `2: scope kind text`, `3: scope UUID`, `4: value text`, `5: unit text` |

For schematic components, `rotation` is 0, 90, 180, or 270 degrees encoded as u16; `side` is 0 top or 1 bottom; `stack` is 1 for the supported two-copper-layer stack. A coordinate is an i64 count of 1/10000 mil. `layer_mask` bit 0 is top copper, bit 1 bottom copper, bit 2 top mask, bit 3 bottom mask, bit 4 top silkscreen, bit 5 bottom silkscreen. A through-hole pad sets both copper bits. More layer bits require a later released version. `shape` values are 1 rectangle, 2 circle, 3 rounded rectangle and 4 obround; a circle requires equal width/height and all pads require positive dimensions and nonnegative drill. `electrical_type` values are 1 input, 2 output, 3 passive, 4 power input, 5 power output, 6 no-connect and 7 bidirectional. `layer` values are 1 top copper, 2 bottom copper, 3 top silkscreen, 4 bottom silkscreen, and 5 outline. `primitive` values are 1 line, 2 closed polygon, 3 circle, and 4 text.

Schematic sheet field 4 defaults to 196,850 native units (approximately 0.5 mm) and field 5 defaults to true when omitted. The writer omits fields holding these defaults, preserving the established fixture's record layout. The editor accepts a snap interval from 0.05 to 10 mm. These are document settings; the PCB editor maintains its own session grid.

Sheet fields 6–8 are u16 column count, row count and zone origin (0 top left, 1 top right, 2 bottom left, 3 bottom right). Fields 9–12 are i64 native lengths for left, top, right and bottom margins. Fields 13–14 are booleans for zone labels/divisions and the Copperfold title block. Fields 15–18 are UTF-8 title, document number, revision and drawn-by text. Omitted fields take the built-in defaults (8 × 4 zones, top left, 1,968,504 native units per margin, zones and title block shown, empty parameter strings). The default style emits no additional fields. Existing width and height remain authoritative.

Graphic `geometry` is a nested byte string. Every primitive begins with `stroke_width: i64` (native units). Line then has `x1,y1,x2,y2: i64`; polygon has a `u32` vertex count followed by that many `(x,y): i64` pairs, with at least three vertices; circle has `cx,cy,radius: i64` with positive radius; text has `x,y: i64`, `rotation: u16`, `height: i64`, `utf8_length: u32`, and that many UTF-8 bytes. `stroke_width` is nonnegative; zero means no stroke for a polygon/circle and is invalid for a line. A polygon's last vertex is implicitly connected to its first and the first vertex must not be repeated. All lengths are checked before allocation; trailing bytes are malformed. Footprint legend records use their own polyline layout from tag 32 above. Vertices follow the stroke order and a repeated first point closes the path. Symbol and footprint graphics use coordinates local to their parent, while PCB graphics use board coordinates. The format of graphics is deliberately project-owned; it does not claim Altium record-byte compatibility.

## Released versions and migrations

Version 1 is the first released schema. Intra-release development edits may change draft bytes without a public version bump; before release, freeze this document and golden fixtures. A released change in meaning or required fields increments the document kind's major version once for that release and supplies a migration from each supported prior released major. Readers reject newer major versions for editing. A minor version may add only optional fields that older readers can retain without changing meaning. Migrations produce a new document file through the same safe-save path; a failed migration leaves the old file and history intact.

## Save, history, and interrupted Save All

For one dirty document: write a sibling temporary file; flush file data; validate its CFB streams and hashes; archive the previous working file if one exists; atomically replace the working file using the OS-specific replacement primitive; flush the containing directory where supported; then mark that document clean. Do not mark clean before replacement succeeds. History entries are named by UTC timestamp, document revision, and short hash under `.eda/history/<document_id>/`. Retain the most recent ten saved versions; older entries beyond 30 days may be pruned, never during an active save. The first save has no predecessor to archive.

`Save All` writes and flushes `.eda/save-all.intent` with an operation UUID and the ordered list of dirty documents and their prior/target revisions. It then saves each document, then the manifest if dirty, and removes the intent after all replacements finish. This intent is a diagnostic marker, **not** a project-wide atomic commit. A crash can still leave documents from different moments. On reopen, a remaining intent identifies a possible interrupted Save All; if every listed target revision and hash is present, it can be classified complete, otherwise the loader reports which documents differ. Without an intent, a schematic revision newer than the PCB's last applied source revision is an ordinary pending ECO, not proof of a crash. The UI offers each retained document version for manual inspection/restoration and never silently rolls back a set. The per-document history may lack a coherent set; the loader states that limit. [Altium local save/history behavior](https://www.altium.com/documentation/altium-designer/saving-projects-documents)

The loader checks manifest syntax, relative paths, document kind/version, CFB integrity, persistent ID uniqueness, references, and saved ECO lineage before exposing a writable session. Corrupt or unsupported documents open only in diagnostic/read-only mode; neither desktop nor MCP may overwrite them. A text inspection export can be generated from readable records without modifying the source.

### Backup and Local History

2026-12-21 · [R02e A, H1–2](retro-02-recovery.md#a--backup-and-local-history-preferences) · PRJ-001, PRJ-002, PRJ-003. The user profile stores the optional `recovery` settings in `preferences.json`. A missing section inherits disabled Auto Save, 30 minutes, five rotating slots, seven days of ZIP history, no Auto Save history and no global repository. Existing explicit settings take precedence. No manifest change or conversion of native archives is required.

The visible desktop runs one elapsed-time schedule across its open projects and free editors. Its worker snapshots committed dirty documents. Text being typed, unfinished commands and selection are outside the copies. A background-only session still honors ordinary save history. The default backup root is `Recovery` under the Copperfold configuration directory. Each writer creates a separate namespace. Within it the original owner path and document UUID identify a slot group. A profile index in `RecoveryIndex` records times, write order, source, revision, companions and SHA-256. Rotation uses write order even if the clock goes backwards. The index also records the proposed digest before replacing a slot. After a crash the reader accepts the matching copy. Occupied or damaged slots are preserved and rotation continues in a fresh directory. Backups leave the working file, dirty state and undo history intact.

Use Preferences → Data Management → Backup → Show recovery copies. Extract a chosen version to an unused name with the original extension. The original location is excluded even when the file is missing. Discovery reports unreadable indices separately and lists readable and unavailable companion paths. This list describes existing project membership and does not establish a dependency graph. Use File → Open on the extracted copy. To recover a project, prepare a fresh directory containing the matching manifest, libraries and other required documents at the relative paths in that manifest. Replace no originals. Individual backup times can differ. The normal loader checks dependencies before project editing. A free sheet can carry cached symbols and still require source libraries to update them.

Each ordinary replacement requires a durable predecessor. A separate ZIP stores exactly those predecessor bytes under the original leaf name. Local project ZIP paths mirror source subdirectories under `History`. A global repository uses a hash of the manifest path as its project directory. The default global path is `Repository` under the profile. Free files have separate owner directories under profile `History` or the configured repository. Switching destinations leaves prior archives in place. `HistoryIndex` tracks sequence numbers, timestamps, labels, digests and outstanding copies per owner. Ordinary versions use `Stem.~(n).extension.Zip`. Optional Auto Save history adds an `AutoSave-<UTC nanoseconds>-` prefix. Existing names are skipped. Every publication checks the archive and its single extracted member.

A ZIP or cleanup failure after replacement produces a warning. Each replacement records a private retry marker beside its native predecessor before attempting profile access. A later publication for that owner retries recorded pending copies, including failures to lock the profile index. Group saves process the ZIPs after the replacement loop, including on partial failure. The desktop queues free-file history on a worker and drains it on exit. ZIP retention protects labels, all versions within the configured period and the ten newest ordinary saves. Native predecessors have independent protection for at least thirty days. Cleanup requires a corresponding expired and verified index record and skips active Save All intents. Legacy or otherwise unindexed native files stay in place. Inspect private history on the Local History page to see the locations and sizes of current, older or possibly abandoned Save As bindings. Inspection never removes them.

### Storage Manager and version comparison

2026-12-21 · [R02e B, H3–4](retro-02-recovery.md#b--compare-current-work-with-saved-revisions) · PRJ-001, PRJ-002. Open Storage Manager from Panels or History & Version Control. Select files in the upper list. The lower list combines the working document, disk contents, retained saves and Git revisions. Classic View separates Git. Show Autobackups adds optional AutoSave history. Ctrl selects individual rows and Shift extends a range. Open inspects a read-only version. Select exactly two versions for Compare. For two named open documents use Project → Show Physical Differences → Advanced. Project Options → Comparator sets Find or Ignore by change type for this project path under the local profile’s Comparator directory. Navigation in System preferences sets default dimming. Selection in Differences highlights the matching IDs in both previews. Project previews use the loaded libraries to draw symbols, locate bindings, compare connectivity and resolve pad shapes. Library previews isolate one definition. Missing geometry stays unresolved. Text comparison uses a common scroll area with aligned line numbers.

The history index associates ordinary ZIPs with the predecessor archive name and digest. Separate events survive identical content. Legacy native versions have their own label map in the index. Labels protect entries from routine pruning. Revert to writes and verifies the previous bytes and a sibling `.origin` provenance file before replacing the saved member. The ZIP writer reads that provenance on publication or retry. Project revert requires clean saved documents, validates the candidate with current peers and advances the session revision while clearing Undo. Restore to Editor remains a separate undoable action. Delete and Purge History preview affected versions and paths. Purge applies its minimum per document, including hidden AutoSave entries. Rotation files remain outside the deletion set. Check the refreshed list after an interruption before retrying.

Storage Manager file operations leave Git staging unchanged. Copying a whole project uses the project copy dialog. Ordinary Paste creates nonmembers. Before deleting a project member, remove it from the project. A nested folder rename stages reviewed files at a new path, publishes changed member links, then retires reviewed sources. Resolve a remaining `.eda/rename.intent` against the manifest before further edits. A folder rename carries verified private predecessor files and updates their index links. Unknown private files, shared directories and pending retries block relocation. Retained output job references protect Copy Files sources and planned output folders.

## Required fixture tests

1. Golden v1 manifest and CFB documents reopen with identical authoritative objects and persistent IDs. A second save without edits produces identical document bytes.
2. Unknown optional field survives a read/edit/save of an unrelated known field; an unknown required field fails with its stream, tag, and field ID.
3. Each missing/truncated/hash-mismatched stream fails with a named diagnostic and no rewrite.
4. Inject failure before temp flush, after temp flush, after history archive, before replacement, after replacement, and before intent removal. Check which current or history version remains readable and whether Save All is classified incomplete.
5. Save the schematic alone, then reopen: show pending ECO, not interrupted Save All. Interrupt Save All between schematic and PCB replacements: show the intent and both document revisions.
6. Reject a path that escapes the project directory and two manifest entries that resolve to the same document.

**Implementation note, 2026-11-29:** The v1 manifest, output job, and CFB reader/writer are implemented. The checked-in [empty ECO fixture](../../fixtures/power_io/README.md) and separate [routed golden fixture](../../fixtures/power_io_routed/README.md) have frozen SHA-256 values in `SHA256SUMS`; tests load their exact bytes and confirm no-edit saves retain identical binary documents. The routed fixture includes readable `footprint_geometry.json` and `board_layout.json` exports. Older draft PCB files without an empty `Rules/Data` stream remain readable; new saves include it. Optional fields, records, and streams survive a model edit. An intent with prior/target hashes classifies interrupted Save All files; an incomplete set blocks writable open and `copperfold recover inspect` reports each file's state. A [repeatable native save benchmark](../benchmarks/reference-machine.md) measured 500,000 track records on Linux. Interactive version restoration, fault injection at each flush/replacement stage, and a standalone general text inspection grammar are still pending. The native format is not yet a released compatibility promise.

Footprint pad shape field 9 uses code 1 for rectangle, 2 for circle and 3 for a rounded rectangle with default corner radius equal to one quarter of its shorter side. Older rectangle and circle records retain their original meaning. The pre-release format added shape 3 on 2026-11-30.

## Gate 6 recovery behavior, 2026-12-01

Save All publishes a complete, flushed intent through sibling rename before document replacement. Each archive is also published after its payload flush. On Unix, the save path flushes the affected directory entries including intent publication and retirement. Windows uses file flushes and file replacement. Directory-entry durability on Windows remains unverified. A subsequent writer retires a completed intent before its next save. History pruning follows successful save completion.

For an interrupted existing project, `copperfold recover inspect <manifest>` lists observed states and revisions. The desktop offers to open a new recovered project. The equivalent offline command is `copperfold recover prior-copy <manifest> <new-directory>`. Recovery holds the project lock, obtains the pre-save manifest, uses the prior SHA-256 for each affected document to select current or archived bytes, copies unaffected documents from the working project, then reopens and validates the result. Missing verified bytes stop reconstruction. This action leaves the source working documents and intent available for inspection. [Crash matrix](../verification/gate6/README.md)

[R02e C](retro-02-recovery.md) update, 2026-12-21. New journals add a binding with the manifest filename, target manifest text and SHA-256 over the operation, ordered entries, filename and target text. It detects inconsistent metadata. It cannot authenticate the author. Older journals lack this binding and cannot prove the original owner or completeness of their entry list. Even when every listed file matches its target, preserve legacy journals and require explicit recovery to a separate copy. Verify observable identities, paths, digests, revisions, prior membership and the completed design before retiring an outstanding journal. The existing inspect command retains its array or null result.

On failed open, Project Recovery lists prior-copy evidence separately from salvage. Use `copperfold recover candidates <manifest>` to inspect the same alternatives offline. Select a token and run `copperfold recover extract <manifest> <token> <new-directory>` with the same source and profile. Retry discovery if the selection changes. Candidates include valid sibling replacement files, History ZIPs, native Local History, rotating backups and committed local Git versions. Scratch CFB files have no path binding. A matching document ID cannot establish lineage, so inspect the design before using it. Each salvage choice substitutes one member in the current on-disk project. The file list identifies selected or prior-hash bytes and current files that might date from a different save.

Both paths stage an independent copy with original identities, recorded attachments, Copy Files inputs for all job profiles and project simulation setups. Choose an unused directory outside the source. Cancel or Escape leaves the project unchanged during review. Choosing Recover and Open Copy commits to publication and waits for its outcome. Staging checks embedded assets and project dependencies before exclusive publication. Keep the original for comparison. Storage Manager can open or extract independently validated local rows to fresh names while damaged entries block history mutations.

On 2026-12-01 the pre-release profile added obround code 4, with end radius equal to half the shorter dimension. An older symbol without field 7 has an empty alternative list.

The desktop Local History dialog and session API can stage a retained schematic or PCB version in the live editor. The owner checks the requested revision, validates the archive's native integrity and identity, checks preserved extension data, and validates references against the other open documents. A successful restore uses the current revision sequence and one undo transaction. Save is a separate action. Restoring the entire project after an interrupted Save All uses the existing recovery procedure.

PCB component record 41 can include a manual overlay designator. Fields 8–13 store local X and Y (native i64), rotation (u16 degrees or field 22 in microdegrees), text height and stroke width (native i64), and visibility (bool). All six must agree as a set. Height must exceed a positive stroke. Absence keeps the legacy placement and encoding.

PCB pad record 42 optionally stores the placed pad’s solder and paste radial expansions in fields 5 and 6 (native i64). A missing field inherits the applicable rule. Via record 45 optionally stores top and bottom tenting in boolean fields 7 and 8. Absence means exposed. These fields leave earlier documents byte-identical until edited.

### Assembly variants

The optional `[extension.variant.<uuid>]` manifest section stores quoted name and description. Each exception uses `not_fitted.<schematic-component-uuid> = 1` or `comment.<schematic-component-uuid>` with a quoted UTF-8 string. Absence means inherit. The Output Job’s `extension.assembly` section optionally stores a quoted `variant_id` and independent file and placement-column flags. Old jobs keep their original columns. [Decision 0011](../adr/0011-assembly-variants.md)

A variant can store `vary_paste = 1`. Omission uses the common stencil. The named release manifest includes its assembly variant UUID, display name and project manifest revision.

Placed PCB pad tag 42 uses optional boolean fields 7–10 for fabrication top/bottom and assembly top/bottom and field 11 for explicit component-side assembly access. Via tag 45 uses optional booleans 9–12 for the same four assignments. An absent flag is false.

Schematic Main component record field 9 stores a Boolean local-X reflection applied before rotation. Writers omit it for the default unmirrored state, preserving existing fixture bytes. When present it is marked required so a reader that cannot interpret mirrored electrical pin positions rejects the document. The pin and footprint binding records keep their persistent IDs. Added 2026-12-04.

## Hierarchical schematic members

The original schematic keeps its document identity. Every child is an additional manifest member of kind `schematic` with its own document ID, revision and CFB file. Sheet record field 19, a UUID, identifies the owning child file when present. The root file omits it. A loader verifies ownership and parent references before opening the tree. Existing single-sheet projects need no rewrite.

The schematic `Main` stream uses three additional required record tags. Tag 7 represents a sheet symbol with fields 1–4 for parent sheet UUID, child sheet UUID, X and Y. Fields 5 and 6 store explicit width and height together in positive native lengths. Both fields are required when present. Older symbols use a width of 8,000,000 native units and a height of `(entry_count + 2) × 2,000,000` native units. Additional sibling instances carry required UTF-8 field 7 with their unique channel designator. The original symbol omits field 7. A repeated child must be a leaf with an owning symbol on that same parent. Only the parent file changes when adding an instance. Compiled objects are transient. An entry occupies a distinct point on its symbol perimeter. Tags 8 and 9 represent a sheet entry and a port, respectively. Fields 1–5 hold owner UUID, X, Y, UTF-8 name and I/O type. The owner is the sheet symbol for an entry and the child sheet for a port. Port record 9 can carry optional positive native length field 7. Omission fits text. The u16 I/O codes are 0 unspecified, 1 input, 2 output and 3 bidirectional. Coordinates use the usual native lengths. Components and their pin-binding records travel together. Unknown optional fields on a moved record follow its UUID to its new file. [Storage decision](../adr/0012-hierarchical-schematic-documents.md)

Imported symbols may carry a STEP model associated with their default footprint. Symbols/Data tag 20 field 8 stores UTF-8 JSON containing the package-relative filename, STEP text and placement specification. Footprint Pads/Data tag 31 field 10 stores a signed mask expansion in native lengths. Absence inherits the board rule. The import transaction and native history include these fields.


On 2026-12-05 the ESP32-C3 import extended the pre-release library records. A hidden stacked pin keeps its own ID and binding. Footprint pad field 11 sets the radius of a rounded rectangle in native units. Field 12 contains separate `mask` and `paste` entries for an undrilled single-sided land. Each is `"Land"`, `"Closed"` or `{"Window":{"width":…,"height":…,"radius":…}}` in footprint-local native units. Absence preserves the previous land-derived aperture behavior.

### Physical packages spanning schematic files

A multi-part occurrence optionally stores a package UUID and annotation options in its schematic record. Its symbol-library record stores a family UUID, unit number, display mode and optional default lock. Pin records can carry a shared-pin flag and a named hidden supply. The family embeds every selectable unit so reopening a project is independent of the source library. Older single-unit records omit these fields.

One ECO source UUID identifies the physical package. Its footprint can outlive its final schematic occurrence until the user executes the removal ECO. Native validation checks consistent shared package properties, unique slot ownership and a complete normal-mode pin inventory for the selected library device. A change to a package shared between sheet files links their saves through the existing document journal. [Identity decision](../adr/0013-physical-package-and-schematic-parts.md)

A staged PCB gate swap writes an optional field in the board component record containing the two schematic occurrence IDs and their reviewed symbol IDs. The board and its attached copper can be saved before back-annotation. Resolving the request checks the current source identities and pad nets. Saving the resolved change links the board and affected sheet documents.

Imported symbols may carry the source's rights notice in optional UTF-8 field 14 of Symbols/Data tag 20. The writer omits it when absent. The notice accompanies the symbol and its provenance on offline reopen.

Symbol library Pins/Data tag 21 field 12 stores additional footprint pad numbers as a UTF-8 JSON array. The ordinary pin number in field 2 is the primary mapping. Single-pad terminals omit field 12. When present, the field is marked required so older readers cannot silently drop electrical connections. Each placed, footprint-bound multi-land terminal has one schematic binding record per land. Native validation rejects missing, repeated or unexpected members of its group.

### 0.1.0 compatibility baseline · 2026-12-10

The six [0.1.0 native documents](../../fixtures/compat/0.1.0/) freeze the current writer's schema version 1 bytes for candidate testing. Copperfold created Power IO and applied its initial ECO before the files were captured. The regression verifies the published SHA-256 list, opens a writable copy, saves it and opens it again. Both opens must preserve 17 schematic components, 35 bindings, 17 board components, 35 pads, seven nets and an empty ECO. The older routed fixture separately covers tracks and vias. Retain the original bytes when testing future readers or migrations. The public compatibility commitment begins with the release.

### Imported schematic connectivity · 2026-12-13

Schematic Main tag 1 field 20 is a Boolean enabling pin-derived names for unnamed connections. Tag 5 field 5 marks a global label. Both default to false. Tag 7 field 8 carries a UTF-8 JSON object mapping logical package UUIDs to physical designators on additional instances. Missing maps default to empty. Component part options in tag 2 field 11 can include a `no_connect` array of pin numbers. The writer omits defaults. New fields are required when present so readers unaware of their electrical meaning reject the document. [Identity decision](../adr/0014-explicit-sheet-channels.md)

PCB Board/Data record 40 field 6 (wire 5) holds nonempty board legend strokes as JSON bytes using the footprint LegendLine shape, in board coordinates. Absent means empty. Introduced 2026-12-13.

## Simulation attachments (2026-12-14)

Symbol library Symbols/Data tag 20 optional field 17 holds UTF-8 JSON for imported SPICE candidates. Each includes source name, exact source text, SHA-256, definition and optional terminal hints. Omit the field when empty. Older symbols default to no candidates. A selected model is copied into the independent .edasim setup along with its pin map and review state. The source archive is unnecessary after acquisition.

## Custom components · 2026-12-14

A custom component uses the existing symbol and footprint documents. Symbols/Data record 20 has optional field 18 for a JSON array of 3D bodies. Each stores center X/Y, standoff, width, depth, height in native units and a cylindrical flag. Absent means no bodies. The existing field 17 holds the SPICE model and mapping hints. No additional project path is required. See [ADR 0022](../adr/0022-authored-components.md).

### Mechanical placement · 2026-12-14

Footprint record field 7 includes an optional JSON `step` member with name, source text and placement. This overrides any default symbol-package STEP association. Placement accepts the retained KiCad transform or JSON with XYZ arrays for offset in mm, rotation in degrees and scale. Apply scale, X/Y/Z rotation, translation, bottom-side X and Z reflection, PCB rotation and board location. The manifest section `extension.mechanical` stores integer micrometre settings `ThicknessUm`, `HeightUm` and `ClearanceUm` (defaults 1600, 0 and 0). Absent fields preserve older projects. Older writers can drop new optional data. Keep a backup. See [mechanical integration](mechanical.md).

PCB Board/Data record 40 field 7 (wire 5, 2026-12-14) stores nonempty board legend fills as a JSON array of LegendFill objects. Each contains an id, bottom flag and positive triangles of three board points each. An absent field means no fills. Previously skipped source artwork requires reimport or targeted restoration.

PCB Board/Data field 7 now stores BoardGraphic objects. The material is overlay, copper or solder_mask. Earlier records without material decode as overlay. The earlier legend_fills JSON key remains readable. Save the positive triangles and side, with no external image path. See [ADR 0024](../adr/0024-board-graphics.md).

## Power port fields · 2026-12-15

Schematic Main record 5 can carry field 6, a required UTF-8 JSON field when present, containing `style` and counterclockwise `rotation` in quarter-turn degrees. See [styles](mcp.md#power-ports-and-flags). Field 6 also supports the VCC bar style and optional mirrored and hide_name booleans. Missing booleans mean false. Older readers may ignore these booleans or reject a new style. Neither presentation option changes the electrical anchor. A stock port without attached artwork requires global field 5 true. A flag uses PWR_FLAG as display text with global false and never participates in name resolution. Records without field 6 retain their previous label behavior. Older readers reject the unknown required field. Use a backup before editing a project with this build.

Schematic component options (tag 2 field 11) store optional `designator_offset` and `value_offset`. Power metadata (tag 5 field 6) stores optional `caption_offset`. Each point is a text center in native units relative to the owner in its untransformed axes. Absent keys select automatic placement. Manual placement may include a corresponding `designator_rotation`, `value_rotation` or `caption_rotation` in local quarter turns expressed in degrees. A missing angle keeps a legacy offset upright on the sheet. See [ADR 0027](../adr/0027-schematic-captions.md) and [ADR 0130](../adr/0130-manual-caption-rotation.md).

### Appearance extensions

The optional appearance fields above use UTF-8 JSON (wire type 5).
RGB is an array of three sRGB bytes. SymbolInk carries a background flag
and optional line and fill RGB. Optional booleans `local` and `source_hollow` default to false. They track explicit project styling and known unfilled source contours. Component local colors carry fill, lines
and pins. Missing extensions inherit defaults with no net override.
Footprint graphics retain their own encoding. See [schematic colors](schematic-colors.md).

The optional SymbolInk flag `frame_fill` defaults to false. Matching outline
strokes with this flag carry one shared interior. Each stroke keeps its own
UUID, open polyline type, width, vertex order and position in the library.
Display derives the boundary from the stored geometry. A broken loop has no
shared fill. No extra library object or electrical primitive is generated.

### Generic footprint settings · 2026-12-16

Footprint details (field 7) optionally carry `pad_arrays` as an ordered list of [generation parameters](generic-library.md#geometry-and-limits). Empty lists are omitted and missing lists default to empty. The stored primitive geometry is authoritative for fabrication and reopening. External tools that discard the optional settings lose regeneration capability. See [ADR 0034](../adr/0034-generic-pad-arrays.md).

Footprint details field 7 also stores optional closed native point lists `assembly` and `courtyard`. Missing paths default to empty. Only the first array may carry `body`. [ADR 0035](../adr/0035-footprint-artwork.md) defines placement and CAM semantics.

### PCB fills and solid regions · 2026-12-16

Each [fixed copper object](fixed-copper.md) adds a required record with tag 49 in `Board/Data`. The record ID is the shape ID. Fields 1 and 2 are u16 kind (1 fill, 2 solid region) and existing layer code (1 top, 2 bottom). Field 3 stores ordered native points without a repeated closing point. Fills have four vertices starting with a horizontal edge. Field 4 is the lock boolean. Optional field 5 holds the assigned net UUID. Absence means No Net. Files without these records retain their original representation. Older builds may reject boards containing these records.

### Direct PCB geometry · 2026-12-16

Board/Data record 40 uses field 8 for plans containing patterned pours instead of field 3, and field 9 for nonempty legacy board primitive lists. Both use required JSON payloads (wire 5). See [patterned pours](../adr/0043-patterned-pours.md) and [board primitives](../adr/0044-board-primitives.md). Omission preserves the earlier default. Free vias remain regular via records. Older builds lacking these required fields cannot safely edit these boards.

Under [ADR 0137](../adr/0137-pcb-dimension-references.md), record 40 instead uses required field 18 (wire 5, JSON list) for slots, rotated process apertures, cutout radii, custom text width or extended dimensions (references, units, precision, text position or axis). Reject simultaneous 9 and 18, optional 18 and extended semantics in 9. Earlier slots in 9 remain readable. Validate internal profiles against each other and the perimeter. Check dimension anchors against the complete project on load.

### PCB physical rules · 2026-12-17

Board/Data record 40 field 11 (wire 5) stores the [routing policy](physical-rules.md) as UTF-8 JSON when nonempty. An absent field gives empty lists and no active profile. Validate references, names and dimensions on encode and decode. Rule order is significant. Store board UUIDs and stable layer keys, never display row numbers.

2026-12-22 · In routing field 11 each profile may store `mechanical_drill_only`. Absent or false applies the profile drill floor to both processes. True excludes laser vias from that floor. Older strict readers can reject the new member. [Decision](../adr/0139-effective-routing-limits.md).

2026-12-22 · Field 11 planning net intent may include `roles` keyed by pad UUID with `source`, `load` or `terminator`. Omit an empty map. The topology also accepts `horizontal` and `vertical`. Older strict readers can reject these additions. See [ADR 0143](../adr/0143-routing-intent.md).

2026-12-17 · Optional field 11 JSON members `planning`, `generated` (object UUID to generation batch UUID) and `import_notes` default to empty. Omit empty members. Older strict readers may reject populated policies. Derived groups, spatial indexes, trials and scores remain transient. See [ADR 0054](../adr/0054-routing-planning.md).

2026-12-17 · Each size triple in PCB routing field 11 can contain null cells for inherited bounds or preferences. Existing all-integer triples still decode. A pre-change development build cannot read a triple containing null. See [ADR 0048](../adr/0048-kicad-physical-import.md).

## Routed arcs and teardrops · 2026-12-17

[ADR 0049](../adr/0049-local-routing-edits.md). A routed arc uses the existing primitive JSON with optional `routed: true`, a net, copper face, width, direction and four points (center, radius reference, start, end). Absent or false keeps the ordinary drawing semantics of old arcs. PCB fixed copper kind 3 encodes teardrops with the same simple polygon payload as kind 2. Older builds may reject files with these new values. The changes share the in-development 0.5 format.

### Indexed schematic buses

The Main sheet record (tag 1) carries [buses and entries](schematic-buses.md) in field 23, a required JSON array when present. Omit it for empty sheets. The reader validates object identity, sheet ownership, width and geometry. The array contains no compiled nets. Range and scalar labels remain ordinary label records.

### Calculated lands · 2026-12-18

Footprint record 30 field 7 optionally includes `physical.recipe.calculation` with density, fabrication and placement tolerances in µm and nullable `override_size`. SOIC dimensions use either `span` for row centers or `outer_span` for tip-to-tip distance. The manual land settings stay intact. Applied geometry stays in the footprint. Absent calculation is omitted on serialization to preserve existing identities. Older builds may reject these new recipes. See [ADR 0064](../adr/0064-calculated-surface-lands.md).

2026-12-18 · Footprint record 30 field 7 optionally includes `physical.recipe.body` with `below_face_um` in micrometres. Absence retains envelope-only behavior and omits the field from legacy identities. No generated mesh cache or external path is required. See [ADR 0065](../adr/0065-generated-package-bodies.md).

2026-12-18 · Optional Symbols/Data record 24 stores one project solution group per design UUID as JSON in field 1. The record ID must match the group ID and be unique. Empty libraries write no extra records. Existing record 23 and schematic ratings keep their legacy meaning. See [component management](component-management.md).

2026-12-18 · Optional schematic PartOptions.library_revision stores the originating family ID, sequence and digest. The external .cfrev (formerly .edarev) exchange file is independent of the saved project. Missing references need no online resolution. See [portable revisions](component-management.md#p7--portable-generic-revisions).

2026-12-20 · [CM5 C2](cm5-c2.md). Footprint record 30 field 3 contains the optional JSON array of nonplated holes. Each hole may carry a nonnegative `clearance` in native units independent of diameter and mask expansion. Absence uses the board minimum. Footprint pad record 31 field 18 optionally stores package travel as an i64 count of micrometres in the u32 range. Initial placement seeds nonzero lengths into the PCB timing plan by placed pad ID. Subsequent timing edits belong to the board. A STEP model may include an ordered `additional_placements` array after its first placement, sharing one embedded asset. Omission means a single instance. Repeated models allow up to 64 placements and 500,000 triangles total per footprint. Older readers may reject field 18 or omit additional placements and local hole overrides.

## Local project template copies

2026-12-21 · [R01d1](retro-01-templates.md). An ordinary saved project can serve as a local template. The desktop copies the reviewed source set under a new project UUID, keeping document and object UUIDs and persisted document revisions. Histories and session locks belong to their own directory. The source owner lock protects publication and deletion. Acquiring it can create the usual local `.eda/owner.lock` metadata. Deletion removes only selected manifest files.

Project constraints and applied PCB constraints with project scope follow the new project UUID. This changes the PCB data used in a drawing’s source hash. A previously current drawing gets its corresponding new hash. A stale drawing keeps its prior hash. Native schematic links use stable IDs. The copier updates constituent manifest paths and matching Copy Files references in all jobs. It expands literal `[ProjectName]` once in document basenames when creating a project. Adding a reusable template preserves the tokens. Files without changes retain their bytes. A changed native PCB passes through the ordinary encoder with optional-field preservation.

The desktop scans at most 4,096 directory entries down to 24 levels and lists up to 256 projects with a 32 MiB manifest budget. Preview uses a 256 MiB input budget for documents and supporting files. It includes local simulation setups and required Copy Files resources. Other eligible documentation, configuration, image and STEP attachments require explicit selection. Runtime and generated directories are excluded. Filename filtering cannot identify confidential text inside project files or attachments. Review their contents before sharing. The destination must use portable filenames and fit within the desktop’s 259-byte path limit.

### Free schematic symbol snapshots · R02b3c · 2026-12-21

[Free placement E6](retro-02-free-parts.md) uses the ordinary schematic
component records in `Main`, without footprint IDs or pin-to-pad bindings.
A free sheet with placed symbols also has a `Copperfold/FreeSymbols` CFB
extension stream covered by the document integrity manifest. Its bytes are
ASCII `CFSY`, version byte 1, a 32-byte SHA-256 digest of the remaining bytes,
then at most 16 MiB of compact UTF-8 JSON. Version 1 uses the writer's Serde
field order and omitted defaults. The payload is a two-element array holding
the schematic document UUID and a list of definitions. Each definition holds
`library` (logical library UUID), `basename` (display only) and `symbol` (native
Symbol, including its original name, ID, unit/style, pin identities, graphics
and import attribution). Imported physical model IDs are cleared to nil, and
alternate footprints, datasheet bytes, bodies, STEP and SPICE assets are
omitted. No path is used to locate a library.

Only referenced definitions are written, once per symbol ID. Undo of the last
use removes the definition on save. Redo restores it from document history.
The in-memory tab retains the original source identity across undo so a
divergent definition cannot replace it silently. No stream is needed for an
empty sheet. Missing dependencies, conflicting identities, unknown versions,
unexpected payload fields and invalid integrity block free editing. Older
project schematics continue to resolve their libraries through the project
session. Transfer into a project must reconcile these definitions first.

### Reviewed native membership · R02b4 B · 2026-12-21

[Local project membership](retro-02-membership.md) extends the membership
journal to native documents, including mixed selections and generated
libraries. The manifest still commits the whole change. A new file keeps
its native identity and bytes. A local independent file can join in place.
A required native member must exist even when an attachment can be missing.
The library pair can remain alone, including after exclusion of the last
board or sheet. Removing the pair remains a separate reviewed action.
Copy Files inputs listed as attachments remain required for generation.

When a second independent schematic joins the project,
`[extension.automatic]` stores the quoted primary schematic UUID in
`primary`. Each independent file stores one page without child ownership.
On load, the engine assigns secondary document IDs and revisions to their
in-memory pages for editing and per-file saves. It strips those assignments
when encoding standalone pages. Display order has no electrical meaning.
Excluding the primary promotes a surviving page without rewriting its file.
Automatic recomputes at compile time. An entry on a top sheet selects
Hierarchical. Ports then connect only through corresponding entries, and
ordinary labels stay local. Otherwise a port selects Flat and equal ports
join while ordinary labels stay local. Without ports, equal labels join
under Global. Conflicting local PCB names use a label identity suffix.
Legacy and hierarchical projects without this section keep existing scope.
Automatic rejects imported scope flags, local power and buses.
A first link to a saved secondary document adds the owning symbol to the
parent without changing the independent encoding. Additional instances
still use channels. See [ADR 0121](../adr/0121-automatic-hierarchy.md).

The project validates free symbol streams with the free editor decoder.
A new library pair contains the adopted symbols directly. For an existing
pair, each new symbol joins through `[extension.local_symbols]` under its
UUID. Its quoted JSON value holds the base library revision, insertion
index and definition. This keeps the existing library file unchanged during
membership publication. At that revision the project appends missing
definitions in insertion order. The next library save writes the integrated
library. A newer library revision takes precedence, including deletions.
`[extension.free_source]` records source library UUID and display basename
per adopted symbol. This allows placed multipart slots without an unused
first gate and imported symbol-only definitions without physical assets.
No installed library, original source path or global lookup is needed.

A reviewed transfer checks numbered electrical lands and explicit bindings
against the destination library pair. Unsupported swapped mappings require
resolution before transfer. An equivalent imported symbol can retain its
complete physical metadata in the project while the new occurrence remains
unbound. Project saves refresh the free cache for the remaining unbound
symbols. A page that requires project bindings or has no remaining symbols
drops the free-only cache and retains unrelated optional streams.

When the pair is excluded, its supplement and source sections move under
`extension.detached_pair.<symbol UUID>.<footprint UUID>` with SHA-256
digests of both files. Re-adding the exact pair reactivates those definitions.
The review identifies the retained project data. These records contain no
path back to the source directory.

### Addition order · 2026-12-21

[R03b-I](retro-03-insight.md) adds an optional `added` string to `[panel]`, also a JSON array of member UUIDs. The one-based index includes native and attached documents. Duplicate and unknown IDs are invalid. Complete a missing or partial sequence with unlisted members in explicit display order, then by increasing UUID. The first membership edit or reorder freezes this fallback. Append additions in operation order, remove departed identities and retain positions on rename. Neither presentation sorts nor manual row moves change the sequence. Reading old files leaves bytes untouched. Older readers that reject unknown panel keys require an upgrade to read the new metadata.

### Stack construction metadata · 2026-12-21

[Stackup](layer-stack.md) extends Board/Data record 40. Field 10 holds the explicit ordered construction. When present it must be required, as must Vias/Data record 45 field 6 (span mask) and any field 14 (explicit drilling process). An absent field 10 retains implicit two-foil support. See [V08](retro-v08-stack.md). Field 17 (wire 5, UTF-8 JSON) stores nondefault `stack_details`. The fields are `symmetry` (boolean), `masks` (top and bottom, each with a material label and optional positive `thickness_um`), `foils` (label by copper key), and `implicit_gap` (optional dielectric label only when field 10 is absent). Without field 17, symmetry is off and there are no additional labels or measurements. The implicit dielectric defaults to FR-4. No metadata defines new layers, process constraints or output apertures.

### Custom terminal leads · 2026-12-22

[Authoring](retro-t07-authoring.md) adds optional field 13 on symbol library Pins/Data record 21. The serialized point is a signed native vector from the electrical pin hotspot to the body. One axis must be zero and the other nonzero. A missing vector preserves automatic lead inference or supplied graphics. Changing orientation never relocates the hotspot. Preserve a backup when opening newer custom definitions with an older editor.

### STEP overrides · 2026-12-22

[T08](retro-t08-mechanical.md) retains the source alongside a PCB STEP override in the existing footprint details JSON, field 7. Optional `step_before_override` identifies an inherited fallback or holds the original embedded model and placement. The effective `step` remains readable without that metadata. Without a recorded override, Revert must preserve the current model. Older writers may drop the recovery information. An independent library copy starts its own override history.

## U04 net color transfer settings · 2026-12-22

The optional manifest section `[extension.net_colors]` stores `compare` and `generate`. An omitted setting is enabled for compatibility. The string `"false"` disables the corresponding step. Only when both steps are enabled can a forward ECO transfer or clear a stored net color. Toggling visibility in a view leaves the manifest unchanged. See [schematic colors](schematic-colors.md).

### Generated terminal copper · 2026-12-22

[ADR 0140](../adr/0140-generated-terminal-copper.md) adds Board/Data record 40 field 19 (wire 5, UTF-8 JSON, required when present). The fixed region remains the copper geometry. The extension holds board teardrop settings and associations from generated region ID to track ID, terminal ID, land geometry, component and pad references where applicable, and original region snapshot. Project validation checks placed terminal data against library geometry on load and save. Omission means default settings and no known owners. Loading an older project does not infer provenance from geometry.

### Room movement controls · 2026-12-22

Board/Data field 12 stores optional booleans `locked` and `members_locked` in each placement room. Missing or false leaves that restriction off. Both default to false on older boards. The original per-component lock list and the imported `placement_only` marker are independent. See [ADR 0141](../adr/0141-room-ownership.md).

### V13 · Pour policy · 2026-12-22

[ADR 0142](../adr/0142-pour-policy.md). Board/Data record 40 field 20 contains the complete pour plan as required UTF-8 JSON bytes when any polygon carries an explicit same-net policy. Use one pour field. An absent polygon policy preserves legacy filtering even in a mixed plan. Earlier readers must reject the required field to prevent silent changes to copper.

### Free-document history contention

[0.11.0 M01](011-m01.md) · 2026-12-23. Preserve the exclusive editor lease and archive overwritten bytes before replacement. Transient allocation contention can append an ordered retry marker under the existing free writer lease. The background worker retries index and replay locks for bounded periods, respecting predecessor order. Persistent failure retains the backup and reports a warning. Save As starts the new target's history independently.

### Reusing a saved native version

[U1](011-undo.md) and [ADR 0151](../adr/0151-native-undo-save.md) apply to project schematic and PCB documents. The owner keeps the first file bytes per edited member and records compact revision and digest information for subsequent saved versions. After updating dependent data, a content lookup suggests a candidate. Require a digest match and complete decoded document equality at the candidate revision before reusing it. Preserve exact original storage dates if present. Use existing publication, backup and recovery controls. The saved snapshot adopts the persisted version. Live stamps continue advancing.

## Imported physical dimensions

2026-12-24 · [M8E](013-m08e.md). Physical policy and pair and timing limits retain their numeric µm units with 1 nm resolution. Whole values retain integer encoding. Optional board minima include measurement offsets for imported centerlines and pad locations in 1/50 nm steps. Connectivity and coordinates remain on the 2.54 nm grid.

Tracks/Data field 6 holds the optional original width in nm. Vias/Data fields 15 and 16 hold the optional diameter and drill in nm. Routed arc records use width_nm. Each scalar applies while its projection agrees with the native dimension. Older records use their native dimensions. Gerber apertures and NC tools can carry additional decimal places for these sizes independently of coordinate precision.

### Pin functions and displayed names

[ADR 0165](../adr/0165-pin-functions.md) stores ordered alternatives and base graphics in the strict symbol display extension. For a nonempty `pin_assignments` map, schematic Main component record 2 carries the entire UTF-8 JSON options object in required field 14, including plain-pin names and visibility overrides. An earlier reader rejects this required field. With no assignments, retain the existing option encoding. At most one of fields 11 through 14 can appear, including duplicates of the same field.

### Ordered sheet graphics · 2026-12-25

[M8K](013-m08k.md) extends schematic Main record 1. Field 25 retains the optional legacy JSON list of independent two-point Lines, Rectangles and Ellipses. A sheet with richer artwork stores **only field 29** for its complete ordered JSON graphics list. Field 29 is required when present. Older readers must stop. The decoder rejects mixed lists, optional 29 and extended artwork in 25. No field means an empty list. This also applies to native sheet templates.

The [native definitions](../../crates/eda-model/src/schematic/graphic.rs) and MCP schema use native integer points. Each object keeps start, end, width_um and RGB color. Interior controls occur in order between start and end. Polygon returns to start implicitly. Arc has one through-point, with a diametrically opposite point for a full turn. Bezier has two control points. Circle uses center and a point on its circumference. Rectangle, Round Rectangle and Ellipse use opposite corners. Round Rectangle also stores corner_radius in native units. A collapsed source mark is designated explicitly. Other zero-size edits fail.

Style defaults to an unlocked opaque solid border without fill. Optional style stores lock, border enable, opacity byte, pen, dash and gap ratios in thousandths of stroke width, residual width in nanometres and independent fill style, RGB and opacity. Native lists retain repeated vertices. The model bounds coordinate magnitude, generated dashes, hatch intersections and path complexity, with at most 100,000 points per figure. Excesses reject the transaction. Use eda.document_get before eda.schematic_set_drawing. Supply the complete ordered list, notes, sheet ID and expected revision. Indices are only meaningful within that revision. Unlock a figure in a separate edit before changing or removing it.

## Schematic directives and class ownership · 2026-12-25

[IO-001/002/005 M8K2](013-m08k2.md) · [Schema](../../crates/eda-model/src/directives.rs) · [Round trips](../../crates/eda-engine/tests/directives.rs)

A sheet with directives writes required UTF-8 JSON field 30 on schematic Main record 1. An absent field reads as an empty list. Each element has an ID, sheet ID, optional source tag, color, lock and either a Parameter Set or Blanket. Store the marker anchor and attachment ID independently of the marker geometry. Ordered properties preserve their identities, text styling and locations. A label's set refers to the electrical owner. Polygon closure is implicit. Imported area semantics and the four exclusion controls survive edits and save. Coordinates use the same native scale as wires. Never persist the recomputed occurrence scopes or area effects as explicit component choices.

Component part options keep native `class_name` separate from instance `source_classes`. The manifest's bus options include `user_nets`, `user_components`, `ignore_nets` and `ignore_components` with absent values false. In PCB routing policy, `user_classes` records whether transfer created a class, its schematic members and the subset actually added to the PCB. On withdrawal preserve pre-existing memberships. `component_classes` stores the physical package source IDs by class. Empty maps are omitted. These PCB records change on reviewed transfer, so the schematic and PCB can have independently saved revisions with pending differences.

The M8K2 source context in `extension.class_context` uses the same quoted JSON convention as the bus settings. Its `source` member preserves the project name and text variables, sheet occurrence paths and source basenames, plus symbol UUID to native occurrence mappings. Expression evaluation uses the live schematic. Raw strings remain in the component options and directive fields.

PCB routing policy optionally stores `kicad_default` when a transferred rule tests Default. The `nets` set bounds the predicate to imported identities, including implicit pad nets. The `supplied` map stores ten bits per source class in [DefaultScope::PARAMETERS](../../crates/eda-model/src/routing.rs) order, least significant first. Membership is derived from the union of these bits across assigned classes, after each reviewed membership change. Old files without this metadata keep their saved Default class.

### Attached power artwork · 2026-12-25

[M8K3](013-m08k3.md). Schematic Main record 5 field 6 retains the original object encoding for stock-only ports. With attached artwork, field 6 holds a single-element JSON array containing the port. An older reader expecting a top-level style fails even while a stock replacement is active. A custom port retains its source role, scope, lock, original reference and Value, active symbol with pin leads and lettering, and private copies of drawing figures with independent color inheritance. Text opacity is stored separately from RGB as 8-bit alpha by field ID, annotation index and pin name/number. Missing alpha defaults to opaque. Palette substitution retains alpha. The pin and annotation offsets use symbol axes. Figure coordinates use source Y up. Field offsets use native contact-relative axes. Manual caption overrides take precedence. Only the enclosing label is an electrical sheet object.

Field 5 is false on sheet-local inputs and all flags. A flag retains the internal name PWR_FLAG and uses the stored Value for the source caption. A physical single-input power component stores `physical_supply_global` on its symbol display, which rejects unknown fields on earlier readers. Its component Value supplies the alias at the physical pin. See [MCP](mcp.md#power-ports-and-flags).

### Sheet text, frames and tables · 2026-12-25

[M8K4](013-m08k4.md) retains optional schematic Main record 1 field 24 for the original list of simple strings. Use required JSON field 31 for the entire ordered list when any entry carries a `sheet` extension. Never combine 24 and 31. Required JSON field 32, where present, records variable bindings indexed by logical and physical sheet IDs. Old readers must stop at either extension. Keep imported expressions in `value`. The layout evaluates them on demand. Missing component lettering alpha means opaque. A color override or palette reset leaves this byte independent.

Coordinates and margins are in native ticks. A frame's local rectangle starts at zero. Its extent precedes reflection about the vertical axis and clockwise quarter turns. The note's position locates the resulting upper left. Text rotation is independent. Four signed margins run left, top, right, bottom. Wrapping with vertical spill preserves imported overflow. Otherwise wrapping clips to height, and unwrapped text follows the clip flag.

Tables store at most 16,384 row-major cells with positive column widths and row heights. A span is columns followed by rows. A covered slot retains its source text and uses [0, 0]. Each grid slot must have exactly one owner. Validate spans and physical extents before display or replacement. The editor addresses the owner. Table lettering retains its own source angles. No computed references, separator fragments, font substitutions or hit rectangles are stored as extra objects.

### Embedded sheet images · 2026-12-25

[M8K5](013-m08k5.md) uses required sheet Main record 1 field 33 for the complete ordered graphics list when an image is present. Fields 25, 29 and 33 are mutually exclusive. Readers that lack this field must reject the sheet. Existing image-free sheets continue to use 25 or 29. The list paints images back to front first, then ordinary artwork. KiCad source order is reversed within the image layer. Preserve that order through edits.

An image has a persistent instance UUID, original file bytes as standard base64, SHA-256 of the original bytes, pixel dimensions and a display basename. No location on disk is needed. Imported center in native units, source scale spelling and effective integer horizontal pixels per inch describe the initial placement. The frame's start and end are the current upper left and lower right. Reflect about the local vertical axis before rotating clockwise by quarter turns. A linked aspect ratio fits and centers the content in the frame, otherwise stretch. Border, hit testing and resizing use the full frame.

The [reader](../../crates/eda-model/src/schematic/graphic/raster.rs) limits an embedded file to 8 MiB, 8,192 pixels per axis and 16,777,216 pixels. Project limits are 1,024 images, three maximum base64 payloads in total and 33,554,432 pixels. Validate original content and size at ingest. Reject animated GIF and PNG, multi-page TIFF and unrecognized encodings. Icon resolutions are alternatives, with the largest PNG preferred. PCX support covers v5 RLE RGB. PNG, JPEG, BMP, static GIF, TIFF, PNM, TGA with footer and ICO are decoded locally. The PDF and print preview share a lossless RGBA PNG rendering with the frame geometry used on the canvas.

[KiCad 10 density](013-m08k5.md) uses the horizontal resolution for both axes. For TIFF truncate the XResolution rational, then convert centimeters to inches and round for ResolutionUnit 3. Other units, including an absent unit, use the truncated value directly. For JPEG use the JFIF APP0 density even after a comment. EXIF alone does not override the 300 ppi default. The decoder requires a JPEG end marker and uses strict decoding. As with KiCad, some damaged entropy streams with an intact end marker still decode to plausible but incorrect pixels. The checksum detects subsequent changes to the stored bytes. It cannot establish the integrity of the original source.

### Pad mask and via process provenance · 2026-12-25

[M8L](013-m08l.md) adds required JSON fields on wire type 5. Omit default values. Older readers must reject documents containing these fields.

| Record | Field | Meaning |
| --- | --- | --- |
| PCB Board 40 | 22 | Board process defaults. Covering and plugging each have two booleans in physical top, bottom order. Capping and filling each have one boolean. Absent defaults are off. |
| PCB Via 45 | 17 | `inherit_tenting` flags for top and bottom, plus `process` in the same arrangement as board defaults. A null process value inherits. |
| PCB Pad 42 | 13 | Optional source tenting pair in footprint-local front, back order. Null in a pair denotes inheritance. |
| Library Pad 31 | 20 | Same source tenting pair for imported library pads. |
| Library Pad 31 | 21 | One-sided plated land mask. True selects local back, false selects local front. Absent leaves ordinary aperture behavior intact. |

Via fields 7 and 8 still express the effective tenting. Inherited faces must agree with board fields 4 and 5. With no field 17 both tenting flags are explicit, preserving old projects, and fabrication processes inherit. Editing a via, copying a routed channel and replaying history carry the choices with the via identity. Regenerate the schedule from current board state.

## PCB strings · 2026-12-25

[M8M](013-m08m.md) uses required wire-5 JSON fields when present.

| Record | Field | Contents |
| --- | --- | --- |
| Board/Data 40 | 23 | Nonempty PCB text parameters with separate project and board maps. Absence gives empty maps. |
| Board/Data 40 | 18 | Extended primitives. A text primitive can have a caption with physical component UUID, optional field identity, original expression, active dialect, visibility, upright flag, justification, nominal character width, unsupported attributes and a checked result or review reason. The primitive text is the current expression. |
| Footprints/Data 30 | 7 | Footprint details can include local caption templates without an owner. Placing a component creates separate child UUIDs. Legacy fixed text and its legend strokes stay readable. |

The PCB reader checks owner links, unique named fields on each component, valid geometry and the stored expansion against the current snapshot. Unknown caption members and captions in legacy field 9 fail. Expansion limits are 24 nested references, 1024 expression visits and 4096 UTF-8 bytes per result. A source too large for expansion remains available for review within the one MiB source text limit. No source file, environment or service lookup is needed.

## Copper string review · 2026-12-25

[M8M2](013-m08m2.md) extends Board/Data 40 required field 18. Signal text requires a caption, one anchor and a valid signal layer with no net or drill. Legacy overlay captions need no new fields. The optional `copper_source` holds the original face, decoded KiCad record including source styling, and the import-time resolved value or diagnostic. The record is inert. Footprint anchors in it use the source local frame. Current placement and expression remain separately editable. Older readers reject unknown caption members or unsupported signal text.

The optional `review` holds a per-item disposition and SHA-256 digest over the Stroke revision, choice, UUID, source and active text, geometry, visibility, owner placement and identity, layer order, outline and internal profiles. Changing the lock alone preserves review. A mismatched digest or incompatible disposition is pending even after reopen. A copied primitive cannot inherit approval. Ordinary PCB history restores both text and the matching decision.

Editable PCB captions optionally store a signed `rotation_residual` of less than one degree in microdegrees. Add it to the primitive’s whole-degree rotation before normalizing and applying Keep Upright. Legacy captions default to zero.

### Imported footprint identity and membership · 2026-12-25

[M8N](013-m08n.md) adds optional fields to the JSON details in footprint record 30 field 7. `kicad_id` stores the original item and nickname when present. `units` is an ordered list of objects with a string `name` and ordered string array `pins`. Absent metadata stays absent and an explicit empty list stays empty. `duplicate_pad_numbers_are_jumpers` preserves an explicit false flag. Neither named sets nor repeated pin numbers authorize a copper bridge.

PCB record 41 field 18 stores optional UTF-8 `kicad_id` for the installed footprint. This PCB-owned snapshot supplies owner text substitutions offline. ECO installation or replacement refreshes it from the local model. Missing identity leaves owner tokens unresolved. The schematic request remains in `part_options.source_footprint`. The existing `eda.document_get` and `eda.object_get` queries expose these records by UUID.

### Internal connections and discrete jumpers · 2026-12-25

[M8N2](013-m08n2.md) adds optional number declarations to symbol display record 20 field 23 (`pin_connections`) and footprint record 30 field 7 (`duplicate_pad_numbers_are_jumpers`, `jumper_pad_groups`). Retain row boundaries, number spelling, explicit false and explicit empty separately from absence. A footprint's `jumpers` maps land UUIDs to independent discrete Jumper IDs. Zero disables an ID. Values 1 through 1000 are local to one component. An absent map gives all lands ID zero.

- Schematic component record 2 uses required field 15 instead of fields 11–14 when the part options include `jumper` or a `pin_connections` override. Missing options mean an ordinary component inheriting the symbol declaration.
- PCB component record 41 required field 19 holds nondefault `connections`. The object stores `local` number declarations, `from_symbol` at transfer, `source_board` preservation of the as-read placement, `discrete`, `comment`, `jumpers` overrides by footprint land UUID and `hidden` discrete IDs. No field preserves the legacy default. PCB pad membership remains in the pad and net records. No trace or drawn wire is encoded.
- Each number declaration has nullable `duplicates` and `groups` members. Groups are arrays of arrays of number strings. Rows sharing a member remain separate for editing. Only valid rows contribute links. Effective declarations follow [N2-D1 and D5](013-m08n2.md#decisions-after-discovery).

Read with `eda.document_get`. Write with `eda.connections` using the current `expected_revision` and one `edit`. The same operations apply through the engine's `connections` command. IDs below are UUIDs. The editor sends complete settings for the target.

| edit.kind | Fields |
|---|---|
| symbol | symbol, settings |
| pins | component, settings, discrete, footprint, comment |
| footprint | footprint, settings, jumpers |
| pads | component, settings, discrete, footprint, comment, jumpers, optional reset (true to release an omitted source-board setting into inheritance) |
| net | pad, net or null for No Net |
| display | visible, optional component or net, neither for all |
| place | footprint, designator, position in native units, optional copy source board component |
| remove / back_annotate | component |

An empty settings object resets a placed override. Use explicit false and an empty group list to disable both inherited settings. Setting a jumper net changes all contacts of that internal link. Update Schematics copies only the component model, type and identifying Comment for discrete jumpers.

## Custom lands and independent mask rectangles · 2026-12-25

[M8N3](013-m08n3.md) and [ADR 0176](../adr/0176-custom-land.md) extend the following records. New fields use type 5 UTF-8 JSON. Writers omit defaults. The additional field IDs are required for readers encountering those records, so older readers cannot discard the new policy and reinterpret a custom land as a simple pad.

| Stream and tag | Field | Content |
| --- | --- | --- |
| Footprints/Data 30 | 8 | Full footprint details in place of field 7 when a footprint allows solder mask bridges, excludes the part from BOM or carries a zone connection choice. Other definitions retain field 7 when details are present. |
| Footprints/Data 30 | 6 | Existing mask artwork list. A filled four-corner path of zero stroke width can represent an independent mask rectangle with its own UUID. |
| Pads/Data 31 in footprint library | 22 | Custom land clearance choice, JSON string `outline` or `convexhull`. The pad still carries its physical anchor dimensions and shape (fields 5, 6 and 9). |
| Pads/Data 31 in footprint library | 19 | Pad frame can include `reverse_joins` for reflected source geometry and `max_error_nm` for curve approximation. Omission gives ordinary handedness and 5,000 nm default chord error for custom contours. |
| Board/Data 40 | 24 | Boolean true for `allow_soldermask_bridges_in_footprints`. Omission leaves the board exception off. |

The footprint details carry the filled polygons and stroke widths in footprint coordinates, linked to the definition pad by UUID. The effective land includes the physical anchor. Primitive boundaries inside that union have no electrical significance. An edited contour replaces the linked polygons with one filled path. Placed pad identity, pin and net remain on the existing PCB records. The independent rectangle follows the footprint when placed or flipped and remains fixed during edits to a single pad.

### Placed component extensions · 2026-12-25

[M8N5](013-m08n5.md) · Record 41 stores one normalized PCB placement angle. Field 5 preserves the previous integer degree encoding, now covering 0–359°. For a fractional placement, required field 21 replaces field 5 with an i64 in [0, 360000000) microdegrees. Field 22 similarly replaces field 10 in the optional local designator group. A missing required angle, conflicting representations or an out-of-range value fails decoding. JSON uses numerical degrees and keeps the integer form for whole degrees. Mechanical drawing ink may include the residual thousandths of a millidegree in `microdegrees`. Independent process windows may include a local `rotation`, default zero.

Field 23 stores standalone electrical placements’ imported assembly flags as required JSON when present, separately from pinless hardware field 20. Pick and Place uses these flags on a standalone board without a schematic or variant. Linked projects still require a current schematic owner. Legacy records without standalone flags cannot establish the source exclusions and retain the missing-owner diagnostic.

### Native hatched connections · 2026-12-27

[M10](015-m10.md) · [ADR 0193](../adr/0193-hatch-contact-policy.md). PCB Board/Data 40 uses exactly one required complete plan when nonempty. Field **30** (wire 5) precedes 25 (source or locked), 20 (same-net policy), 16 (KiCad thermals), 15 (overrides), 8 (pattern) and 3 (base). It retains the complete plan when a nondefault pattern requests automatic links, including dormant settings. Reject conflicting encodings, enabled patterns passed off under older fields and excessive work. An absent pattern is default solid. An explicit prior pattern without `automatic_links` retains disabled behavior. Derived copper remains absent from the file.

### Free mechanical bodies · 2026-12-27

[M11](015-m11.md) · [ADR 0194](../adr/0194-board-assembly-bodies.md). Board/Data 40 field 31 stores the required assembly when nonempty. Its absence denotes no free bodies or scoped clearance rules. Body identity, source basename, accepted STEP data, link flag, board position and side, millidegree rotations, mirror flags, signed micrometer standoff, opacity, visibility and lock travel with the board. Scope references retain IDs on deletion to avoid accidental retargeting. The local refresh path, parsed meshes and computed clearance results are outside the file.

## Sheet numbering · 2026-12-27

[ADR 0195](../adr/0195-sheet-numbering.md) · [SCH-016](016-m02.md). The manifest extension `extension.copperfold.numbering` stores the numbering record in `data` as quoted JSON. Logical order and numbers use sheet IDs. Compiled order and overrides use occurrence IDs derived through the hierarchy. Display labels, path strings and row indices are never keys. An absent section preserves legacy pagination. Omitted numbering differs from an explicit empty string.

Schematic Main tag 1, field 34 is an optional Boolean marking an intentionally empty document number. Omit when false. When the number is empty and this flag is absent, retain the historical document filename fallback. The project extension stores no competing document number.

### Physical schematic prints and references

[ADR 0196](../adr/0196-physical-schematic-output.md) · [M3](016-m03.md). Without a physical expansion profile a schematic print retains logical IDs. Physical profiles select M2 occurrence IDs. The manifest extension `extension.cross_references` carries the project scopes and resolved formatting. Main terminal records 8 and 9 add optional field 8 for hidden references (absent means visible when enabled). For flat off-sheet connectors only, port record 9 sets bit 2 of required I/O field 5 so old readers refuse the unknown electrical type. Do not downgrade it to an ordinary port.
