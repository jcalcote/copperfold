# M7 design comparison, 2026-12-27

9e07b751bf44cbdca8223fed83d336a060572d1e against 09d0e6cb and REF-112. Original discovery numbers and source letters refer to 016-m07-discovery.md. Verdict revise before implementation. H1–H4 have substantial support, but D1–D3 leave safety-relevant interpretation open.

## Forward trace

1 → Scope H1/A, B4. Keep rules mode separate from managed constraints. Missing surrounding visual and alternate panel checks D6.
2 → H1/H2/A, RUL-007. Actions broadly covered. D3/D6 for import targeting, pending and disabled semantics.
3 → H1/H3/A. Priority controls and insertion D1/D6. Layer/arc test covered, combined width and impedance need disposition.
4 → H3/A, RUL-004. Correct scaled example, no explicit routing comparison D4.
5 → H3/A. Tool and batch test present, checker dialog layout and dual-column recovery D4/D6.
6 → H1/H3/A. Claim about online unaffected has no actual online gesture, master/type and marker tests D4.
7 → H3/A. Forced type, winner, attribution present. Mixed/capped coverage D1/D2.
8 → H3/H4/A/B. Report generation and stop stated. Separate marker/report modes and output evidence D4/D5.
9 → H3/A. Three surfaces named, no explicit cross-probe or alternate panel test D4.
10 → H3/A. Waiver isolation included, alternate overlap gestures, removal and stale state need checks/dispositions D2/D4.
11 → H4/B RUL-008. Missing automatic open, stale recovery details, filtered coverage D5.
12 → H4/B. Safe subset sensible, specify repair targets, separate checks and preview D5.
13 → H4/B. Shelved only exercised, no modified and no explicit DRC-vs-health truth table D5.
14 → H3/H4/B. Safe output departure reasonable, lacks success and freshness oracle D5.
15 → B/B4. No contract for schematic boundary D7.
16 → A. Tutorial stops at launch. Label Power IO substitution, include investigation, correction, rerun and record untested steps D7.
17 → H1–4/A/B. Remaining ambiguities D1–D6. Acceptance must distinguish unverified appearance from observed interactions.

## Reverse trace

- H1 Rules editor, set lifecycle, priority and move from M, V46 and REF-112. Native immutable IDs, deletion review, locked unsupported rules, persistence, undo and stale handling local safety. A needs D1/D3/D6.
- H2 import/export grouping and three conflicts from M and REF-112. Native format, mapping preview, atomic rejection, local force decisions and separate-copy identity local. A needs D3.
- H3 force controls and ordinary-before-extra from D,M,V47,V51. Attribution D,I,V48–49 and release R. Independent finding identity, coverage refusal, headless, stored choices and stale refusal local safety. A needs D1/D2/D4.
- H4 controls and optional health section H,V9–21. Manual restoration and repour P, separate DRC E. Reviewed fix, deliberately preserved shelving, stricter output refusal and non-disableable integrity local. B needs D5.
- A tutorial T, width derivation D,W,A and B4. KiCad, dual desktop, compact, safety and numeric cases local. B structural H/E/P and project validation S. M6 control and duplicate admission from B4. RUL-007/008 undecided status cannot establish disposition.
- Additional evidence after discovery only: REF-112 NewRuleSet, DisableRuleSet and RuleSetAlreadyExist original stills inspected 2026-12-27. All Rules and set contexts offer Import Rules and Export Rules. Name modal has focus, Add and Cancel. Disabled set has star and Disabled text with dim descendants, member checkmarks retained. Conflict dialog identifies set and gives three choices with consequences. Baseline physical.rs 270–320 resolves first present per dimension and cell and retains floors, reporting.rs 192–215,276–289,429ff exposes separate max, finding identity and availability. Desktop diagnostics/drc.rs has horizontal categories, separate online/master, marker and file flags, JSON report test and independent full snapshot. No live testing or implementation approval.

## Findings

D1 blocking H1/H3 A [M,W,D, B4]. Define per-cell versus whole-row precedence explicitly. Top min-only .15 over lower max-only .22 on .24 track can yield pass or fail today under two readings. Specify priority insertion for new and duplicate, reordering controls, partial values and effective conflict refusal, min and max Batch gates, default and inherited cells versus forced-set-only contributions. A preferred-only row must not invent a forced bound. Preserve locked KiCad floors and M6 applied/local restoration. Test both priority directions, exact surviving bound and origin across preview, commit, batch, undo and reopen.

D2 blocking H3 A [D,R,I, local safety]. Pin counts, identity and coverage when one winner is both ordinary and forced, two matching forced sets, exact cap before or during forced work, and disabled/deleted/replaced required set or Batch type. A failed set removed while required must not make release clean. Distinguish voluntary unforce from missing mandatory coverage. Verify capped or scoped run cannot reuse full coverage, same-name replacement cannot inherit old waiver, stale links refuse changed board, config or file. Require same coverage semantics for desktop, headless and release.

D3 blocking H1/H2 A [M, REF-112]. Define import conflict priority/enable/identity merge and destructive scope. Replace all into Default containing locked floor or mixed width/via row must reject or protect it atomically. Adding enabled data into disabled set must not silently change existing members. Pin local Force on merge and create. Test each conflict, selective export/import, two target sets, distinct net/layer IDs, canceled/stale preview, incompatible layer, rollback, undo and save/reopen. Explicit refusal for moving unsupported members.

D4 major H3 A [D,I,W,A,V48–49, B4]. Require real interactive comparison. Master and type on, route .20 and inspect preview, commit, change layer, cancel, reverse winner, inspect existing narrow and valid sibling, compare marker and batch. Force alone must leave online width unchanged. Toggle online independently, suppress markers versus report, clear and rerun before repair. Locate by report link, Messages double-click and panel selection/details. Exercise waive and revoke, alternate context and Shift+V or record deferral. Show rule, set, measured and required, layer and coordinates on each.

D5 major H4 B [H,E,P,V9–21]. Require automatic check on open, per-check and header toggles, issue-only and severity, context Run Check/Fix Issues, stale banner refresh. Distinguish disabled, unchecked and clean. Include modified unshelved plus intentionally shelved second polygon. Test DRC separately from health even with checks hidden or stale. Report fresh separate count and issue list when enabled, absent when off. Direct and job paths cancel/open without file changes, explicit restore plus dependent repour, undo, redo, reopen, successful regenerated output and verified fill. Explain blocked Generate Outputs vs Altium. Map unsupported checks to named dispositions before code.

D6 major H1–4 A/B [REF-112,V46–49,V51,V54–55,V9–21]. Specify matched states and compact fallback for left search/tree, right summary, priority overlay, focused add/cancel, dirty/disabled/pending deletion and undo, import conflicts, checker tree and bottom buttons, health list, recovery and output warning. Compare typography/icons, selection, controls, adjacent canvas and panel/report states on both backends including empty, populated and stale. Mark substitutions. A generic repeat at compact size does not assure a readable result.

D7 major A/B [T,S,B4]. State the schematic validation route, severity and unaffected control, cross-probe, repair and rerun independently of board health and forced counts. Name tutorial substitutions and blocked steps, include post-run navigation, revision, saved results and clean rerun. Assign explicit exclusions for unsupported paths including related full tutorial, non-width types, report options and validation controls without claiming parity.
