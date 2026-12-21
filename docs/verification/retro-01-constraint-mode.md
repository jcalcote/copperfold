# R01e · Project constraint mode

Baseline e47673a · [C9 contract](../specs/retro-01-constraint-mode.md) · PRJ-001 RUL-002 · 2026-12-21

## Design review

Draft 03fcd69fa7287ed3b27513e1afced0402f7e4494.

First pass r01e_design requested changes. Blocking E2–4 precedence, class identity and conflict handling, plus bilateral dirty and stale ECO safety. Major E5 missing default semantics and migration gate, E3 single-click and lower editor tutorial details, E4 both Rules editor return routes and legacy source operation, E1/E2 deterministic adoption and shortcut paths. Minor inventory of units, undo, grid and adjacent editing features. Amended with concrete counterexamples and sources, pending recheck.

Independent recheck resolved both blockers and all other findings at 105f37de. Corrected E3 to transfer to existing PCB on main path. Final approval r01e_design on 4f9d8e4e5faf48054b6250d1e678d59e7b598f8b, no open design findings.

## Integrated pilot · 2026-12-21 · Linux X11

Disposable Power IO (fixtures/power_io, empty board) with VIN12 label renamed 12V by MCP for tutorial. Second template intentionally lacks the PCB member. Independent historical control from git archive v0.1.0 fixtures/power_io_routed. Separate XDG settings.

- E1. Startup New Project. On legacy template with preference initially on created Tutorial. Preferences → System → General → Advanced, filtered System, turned System.ConstraintManager off, Apply then Cancel. On restart Empty was unchecked. Template with explicit managed mode showed checked. Selecting old template again returned to unchecked. Created Direct in Rules. CLI project create with explicit managed, rules, omitted and bad mode, bad left no directory and omitted used managed. Imported disposable fixtures/kicad_rules/Dual, Rules mode persisted, two classes, eight rules, one profile. Unsupported pair condition reported without global override, fresh MCP readback showed two components, one net and no pending ECO.
- E2–3. Schematic Design → Constraint Manager. Tools → Measurement Units → mm. Click All Nets clearance, type 0.25 Enter. Physical 0.2/0.25/0.25. Ctrl-click 12V and GND. Classes → Add Selected to Class → New Class, checked both members, named Power, set 0.25/0.5/0.5. Via Style 1/0.6. File → Save. Right-click constraints tab → Close. Project context Save. Reopened Settings → Constraints and toggled units. Design → Update PCB, reviewed 31 rows, Validate, saw Power members, values and Pass, Execute, Done, Save All. Attached MCP and separate reload found 17 components, seven nets, seven applied constraints and empty repeat comparison. Top widths in native units 98425/196850/196850 for both members and 78740/98425/98425 for other signals including +5V. Drill and diameter preferred 236220 and 393701.
- E2. Edited source clearance and observed UnsavedConstraints through attached MCP. Ctrl+Z restored proposal access. Opened PCB Manager too. Physical local 420 µm preferred for 12V on top, then changed source. Separate tabs showed dirty indicators and attached MCP identified both owners. Refresh displayed loss warning, Cancel preserved, Discard released source alone. Ctrl+S from PCB constraints dirtied PCB, Ctrl+S from PCB then fresh open retained preferred 165354.
- E3. Repeated inputs through Ctrl+Q before there was a PCB, Ctrl+S retained mm and Physical. Expanded Power showed both members without overlap. File → New → PCB, first save. Before update 0 components, nets and applied constraints. Applied 31 rows through attached MCP, identical Power width readback. On another copy renamed 12V to V_IN and transferred with width intact. Subsequent merge with +5V blocked transfer with explicit Power membership message.
- E4–5. Direct schematic → Design → Source Rules. Changed clearance to 0.3 mm. Saved and validated then executed 25 changes. PCB Design → Rules. Physical, 12V Top clearance 350 µm. Switch to Document View, both Tools and Properties return routes. Apply then changed to 450 and Cancel. PCB Save. Repeated comparison empty. Design → Migrate Project to Constraint Manager Flow, cancelled once, confirmed Rules retained. Migrate Project from PCB opened PCB constraints. After restart only manager path exposed. Compared all seven resolved Top records before and after, exact match. SHA-256 unchanged for schematic and PCB. Empty ECO. Ctrl+Q in PCB Manager showed 0.35 mm versus 0.3 inherited elsewhere.

### Pilot findings

- Manager decimal precision, class expansion overlap, duplicated Settings widgets, missing branch glyphs, reset on Save and PCB-side missing unit controls corrected and exercised on later builds. Explicit All Nets width must also trump fixture power fallback on new projects.
- Blocking. Injected malformed applied SOURCE_WIDTHS class value on a copy. Reopening silently lowered GND preferred from 0.5 to 0.25. Also found unavailable ECO can have zero rows. Check release and impact consumers before accepting.

- E1 legacy control. Opened v0.1.0 Power IO in desktop after turning preference off. Schematic and PCB retained Design → Constraint Manager with the prior physical rules dialog. Standalone CLI save and new MCP process returned unchanged empty extension map, 17 components, seven nets, no ECO rows. Rechecked the corrupted class in a fresh process after the fix. Open failed with Invalid synchronized group. A test also checks release refusal when comparison is unavailable.

## Independent implementation review

r01e_review requested changes on ee1bf1e6. Linux probes, eight engine tests and attached session guard, CLI creation, disposable Dual import and source inspection. Desktop exercise belongs to the architect.

| ID | Reproduction | Severity |
| --- | --- | --- |
| I1 E2–4 | VIN12 source_net 0.45 and net 0.4 accepted. Repeat ECO empty despite inconsistent source and PCB preferred widths. | Blocking |
| I2 E3 | Class ID equal to manifest ID accepted, dispatch would edit All Nets. | Blocking |
| I3 E2–3 | Caller altered 0.5 to 0.35 before applying proposal. Execution succeeded with residual difference. | Major |
| I4 E3 | Only preferred 0.01 saved below inherited minimum. | Major |
| I5 E3–4 | Local via diameter 0.5 accepted over transferred drill 0.6. Via sizing then failed. | Major |
| I6 E1–2 | Legacy VIN12 compatibility minimum shown as 0.2 despite actual 0.5. | Major |
| I7 E1 | Selecting a second template of same mode could keep previous override. | Minor |
| I8 E5 | Same-revision disk change lost by direct engine migration. Session fingerprint protects desktop. Also check exhausted revision counter. | Hardening |

### Resolution · 2026-12-21

r01e_review independently approved implementation diff 1795f273446afa4262f515ea9f124a66ebf00d90 after 18 focused tests and separate probes. I1–5 fixed. Invalid inputs refused, prior valid via usable. I6 fixed. Display helper and PCB resolver agreed on legacy 0.5 and new 0.2 minima across 50 repeats each. Grid call site inspected. I7 fixed. Independent selection test and startup inspection, plus architect desktop override of Tutorial followed by selection of same-mode Twin reset to checked. I8 fixed. Same-revision external edit retained, overflow rejected and clean migration reopened. Architect repeated from schematic, confirmed Manager opened in Project and compared all seven resolved widths and vias with fresh process. No differences.

Accepted on Linux. Pinned fmt, locked workspace build, all-target Clippy denying warnings, workspace tests (840 passed, 20 ignored), MCP and desktop smoke, parity and Windows GNU all-target compile check passed. Native macOS and Windows, UI disk fault injection and exhaustive diagnostic entry paths unverified. R08 and R09 retain extended rule and ECO audit ownership. No comparison to a running Altium installation.
