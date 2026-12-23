# Y07 · Channel Demo and release reconciliation

2026-12-23 · [Contract](../specs/retro-y07-exit.md) · [Matrix](../specs/workflow-matrix.md#y07--channel-demo) · [Review sequence](../plans/retro-0.8.0.md). Local release build 6f86ce5b. No new interaction decisions. The archived instructions refer to the shipped preview. Current interactions follow reviewed Y03 and Y04.

## Reconciliation

Compared 324f9df..0eedfc6 with the plan and current sources. Seven unique commits. 7acba3c0 covers both selection and numbering. Of 59 changed paths, 22 crate and 11 desktop paths cover Y01–06 and their tests. The remaining 19 documentation, three top-level, three script and one CI paths include release assets, workflow evidence and packaging. Commands in the enum grew from 127 to 130 with 161 today. Named MCP tools went from 169 to 172 with 187 today. All three additions survive. Retention alone does not demonstrate interaction coverage.

[Register](../plans/deferred-capabilities.md). DC-047 and DC-060 remain open. Local snippets and repeated child sheets cover related workflows without providing direct cross-project clipboard or device sheet conversion. DC-061 verified within the inline harness model. DC-300–302 concern duplication, numbering and package grouping, DC-303–308 harnesses, DC-309–315 snippets and input timing, DC-316–321 drawings and templates. Each has its own owner and closure check. DC-190 recurred during Y03 and Y06. The unchanged affected targets passed on retry.

[Current guide](../for-altium-users.md) now describes creating a snippet from the panel, reusing project harnesses and editing drawings directly. The README points to the shipped example. Prior notes remain dated.

## Archive checks

Release tar SHA-256 d4ccf2553a19dc7f07b40c1185d0eb344bd7c3121a65decd75344c69208986d1. Temporary file quota prevented the initial copy. Using ignored workspace scratch space succeeded. Bundled solver, three routed projects and two bus demos passed package smoke. Channel Demo had clean ERC and 42 valid rows. The local website build, home and Atlas browser checks, 62 native presets, ten guided packages and both parity pages passed.

Separate writable Channel Demo copies, X11 and native Wayland, Linux 1280 × 800 client area, same archive executable. Followed all four [release steps](../releases/0.8.0.md) in order. Double-click IO under Bank, BankB_Zone4 tab, fit and zoom. U2_BankB_Zone4 and TP4_BankB_Zone4, read-only feedback and Editor restoring U2 and TP4. Interfaces showed both sets, inline SPI1 · SPI and unobstructed breakouts. [Fresh illustrations](../images/desktop/README.md). Design → Update PCB Document, 18 components and 24 net updates. Validate 42 passed, Execute 42 done. Footprints to the right of existing board. Close, Save All, quit, restart from disk, Design → Update PCB Document from parent reported no changes on both desktops.

Separate packaged MCP processes on untouched control and both saves. Compared original 17 component records and entire track list to saved boards. All retained, 35 total components, eight distinct source IDs for U2, 16 local IO names. D0–D3, SCLK, MOSI, MISO and CS each contained two pads with 16 distinct pad IDs. Zero ERC and ECO. Editing shared U2 in memory gave eight revised drivers in ActiveBOM. Undo removed that value and comparison remained empty. No placement or completed routing claim. Windows and macOS archives not exercised.

Independent y07r re-extracted the archive and verified control and both desktop saves using MCP, inspected captures and site logs. The d4ccf255 archive predates the new screenshots and contains the old flat tree. Repacked 71fd45226874c23d004e14ffa5c3cd998266b343bcb93457640a1438eb7cc7a9 after capture. Both bundled images match current docs byte for byte. Identical executable, regenerated example files with different bytes. Repeated smoke and Channel Demo MCP controls on the second archive. GUI results above refer to the first. Added DC-300 and DC-315 references in parity.

Independent recheck passed 778bf342. No further findings. Grouped Rust gates at [Y06](retro-y06-drawing.md) cover this unchanged executable source. Parity and local links passed after documentation corrections.
