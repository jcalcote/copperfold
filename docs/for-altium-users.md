# Copperfold for Altium Designer users

Extract the full download to a writable folder before trying these examples.

Copperfold is an independent project. It is not affiliated with, sponsored by or endorsed by Altium.

This guide focuses on where Copperfold differs, how to complete common tasks and which results to check. For background on familiar concepts, see the [Altium Designer documentation](https://www.altium.com/documentation/altium-designer). Some commands described there are missing or have fewer options here.

## Install, update and recover

This guide describes the 0.15.0 developer preview. If you have 0.13.0 or earlier, download and install the latest published preview manually. Those versions cannot update themselves. Keep a backup of your entire project directory before saving with a new version.

The managed update walkthrough has been tested on Linux with locally signed packages. Public delivery still needs verification against a published update. Native Windows and macOS installation and recovery remain unverified.

Download the [complete release](https://github.com/jcalcote/copperfold/releases/latest) for your machine. On Windows x64 extract the ZIP and open `copperfold.exe`. On Linux x86-64 extract the GNU tarball and run `./copperfold`. On Apple silicon drag `Copperfold.app` from the extracted tarball to your own Applications folder and open it there. The Windows executable is unsigned and the Mac app lacks Developer ID signing and notarization. Follow your OS security prompts. Leave policy restrictions in place if launch is denied.

You can stay portable. To register a per-user copy choose **Help → Install Copperfold… → Install for me → Finish installation**. Use the new desktop entry, Start menu shortcut or **Copperfold Managed.app** from then on. Old shortcuts still run the original copy. **Help → Installation & Recovery…** shows the active paths. Point CLI and MCP tools at the stable Installation path. Keep each project and its related files together outside the application directory. Copy the entire example folder before editing.

**Updates.** Release builds check GitHub when the desktop opens. Change **Preferences → System → Installation → Automatic checking → Check frequency** to set another interval or **Never**. A check sends no project details. Choose **Cancel** to keep working. **Help → Check for Updates…** works at any time, including without a project. Review the version, size, installation path and notes. **Update now** downloads the matching package in the background and checks it against a release manifest signed by the owner. This check is separate from OS code signing. From a portable release this also prepares a managed copy of your current version. If you changed the extracted example files, use a freshly extracted package for installation and keep your edited files.

Close other Copperfold windows, background owners and MCP clients before choosing **Restart now**. Review unsaved work normally. Cancelling the review keeps your session open. After restart check that the expected projects and tabs reopened. If a file moved, use **File → Open Project**. A failed startup leaves the last healthy installation active. If checking fails, retry later or download and unpack a fresh portable release separately.

**Recovery.** Choose **Done** after installation or restart to return to work. The previous version stays available after an upgrade. Revisit **Help → Installation & Recovery…** to roll back or remove the previous managed copy. Rollback changes only the application version. Older releases might need older project formats. Back up projects before opening them. Removal requires an intact, unused previous copy. Extra files or edited examples prevent removal. The original portable folder always remains yours.

## Open a design

Since 0.11.0, new projects use `.cfproj`, schematics use `.cfsch` and boards use `.cfpcb`. Earlier downloads use `.edaproj`, `.edasch` and `.edapcb`. Open those files directly. Saving keeps the existing names. Keep the whole directory together because the manifest references exact filenames. If you automate file discovery, accept both sets of extensions.

**External changes.** In 0.15.0 open **Preferences → System → General** to choose when to reload. By default a clean project with no undo history can reload automatically. Choose **Never** for manual review through **Files changed**. Even **Always** asks before discarding edits. Reload replaces the entire project and clears undo history. To preserve unsaved edits choose **Back Up Edits & Reload** and note the recovery path. Open the recovery project separately to compare versions. Choose **Keep Editor** to defer the decision. Resolve conflicting changes before saving.

Open **Power IO/power_io.cfproj** from a writable copy of the extracted download. In **Projects**, double-click **power_io.cfpcb** to open the board alongside the schematic tab. Right-click the schematic tab and choose **Split Vertical**. Activate the schematic, choose **Tools → Cross Probe** and click pin 1 of **J3**. The board centers on the corresponding +5V pad. Press **Esc** to finish.

- **Switching designs.** Each Copperfold window works on one project at a time. **File → Open Project** shows recently opened designs. Choose **Local Projects** to explore the default folder or **Browse** for the system file picker. **File → Recent Projects** lists projects you closed. Previous versions recorded openings only, so this menu may start empty.
- **Starting fresh.** Choose **New Project**. Copperfold creates a folder named for your project under the selected parent directory. **`<Empty>`** starts with just the project. Right-click its name in Projects and choose **Add New to Project → Schematic** or **PCB**. Add **Output Job File** when you want saved manufacturing settings. Choose **Copperfold starter** at creation to get all three immediately.
- **First save.** Name each pending document in the same dialog. You can give the sheet and PCB the same name. Saving the group also saves project settings and any new supporting libraries. Cancel keeps your edits in memory. Choose another name if a file already exists.
- **Local templates.** Set **Preferences → Data Management → Templates → Local Templates folder** and choose **Apply**. Put a closed Copperfold project in its own folder there, or use **Add → Local PCB Project** to copy one. A document named `[ProjectName]_Main.cfsch` becomes `Filter_Main.cfsch` when you create Filter. Select the template under **PCB → Local**, review parameters and choose any supporting files you need. **Delete** removes only the selected project manifest. Its design documents remain on disk.
- **New schematic defaults.** Open **Preferences → Data Management → Templates → Defaults → Add → From File → Schematic**. Select a page template or saved native schematic. Check the preview, then **Confirm default → Apply**. A new sheet gets its own copy of the layout and any sheet notes and drawings, including literal notes. Check them for private information. Circuit objects stay behind. **Revoke** stops using that default and keeps the file registered. To change an existing page use **Load Template**.
- **New PCB defaults.** In **Preferences → Data Management → Templates → Defaults**, choose **Add → From File → PCB**. Review the shape, stack, holes and restrictions. The new board starts without the original circuit, artwork or source rules. Use a project template to reuse a complete design. Check the Output Job after adding a multilayer board. A complete copper selection expands to the new layers. A deliberate subset stays a subset.
- **Footprint defaults.** Choose **File → New → Library → PCB Library** in a project. Press **L** on the canvas. Under **Layers & Colors**, click an eye to toggle visibility or a swatch to change color. Right-click a layer name to add a mechanical layer or component layer pair. For a library with several footprints, choose **Use current settings as library default**. Save the library outside the project. Choose **Preferences → Data Management → Templates → Defaults → Add → From File → Footprint**. This reuses the designated layer settings for manual and wizard creation. Selecting another footprint does not change the library default.
- **Symbol defaults.** In **File → New → Library → Schematic Library** use **Tools → Document Options**. Save a local .cfschlib, then select it under **Preferences → Data Management → Templates → Defaults → Add → From File → Symbol**. New libraries take the grid and display settings. Project components keep separate settings. Inspect hidden pins with both **View → Show Hidden Pins** and **Show All Pins**.
- **Output Job defaults.** Choose a saved .cfoutjob under **Defaults → Add → From File**. When adding the file to a project, review each job’s layer mapping. **All destination copper** follows stack changes. **Explicit list only** keeps deliberate subsets. A file with project-specific references may need a portable copy first. Use **Add Profile** for another configuration in the same file. Add an **Output Job File** for a separate save boundary.
- **Moving a project.** Copy the project directory, including its libraries and setups. The `.cfproj` manifest refers to separate files. A spreadsheet, PDF or model linked by web address still needs network access.
- **Existing designs.** Copperfold cannot open an Altium project or write Altium files. Use **File → Import Wizard** for [KiCad projects, standalone documents and libraries](https://jcalcote.github.io/copperfold/start/projects/). You can group several designs in one run. Copperfold writes new native projects and cannot save changes back to KiCad. Inspect the connectivity comparison, unresolved dependencies and manufacturing notices before using the new project. Keep the original.
- **Saving.** Use **Save All** before handing off a revision. Documents save individually. If interrupted, review the recovery choices on reopening and compare the schematic and board before continuing.

### Repair missing documents

With **Preferences → System → General → Advanced → WSM.ManageMissingFiles** enabled, the owning desktop lists missing paths in Projects. Restart after changing this preference. Optional attachments can stay missing while you edit. Recover any required Copy Files inputs before generating their outputs.

Right-click a missing document and choose **Update File Path…**. A file inside the project changes the registered path. An outside file is copied to the original location. For a file already returned to that location, choose **Add Existing to Project…** and confirm replacement. Choose repairs for all missing design files before **Review repairs → Apply repairs**. Check dependencies before removing links. Unsaved work can be retained by restoring the exact original files. After an interruption, check the files already restored before retrying.

For Git projects, **Revert Missing File** restores the indexed version without staging other files. **Revert Local Modifications** replaces an existing saved file with its indexed version. Inspect the staged changes and HEAD first.

## Select related circuitry and place components in order

Use **Tools → Cross Probe** to inspect one pin or pad at a time. Click or press **Enter** over the next terminal to move the highlight. Hold **Ctrl** to jump to the related document. End the tool with **Esc** or a right-click.

For an editable selection, open both documents and enable **Tools → Cross Select Mode** (**Ctrl+Shift+X**). Click a symbol body and **Shift+click** another one. Switch to the PCB and inspect the selected footprints in **Properties**. Pick a pin tip to select only its mapped pads. Other connected copper is highlighted for context. Use **Preferences → System → Navigation** to choose components, pins, nets, dimming, zoom and focus. If a match is missing, check open documents, filters, layers, locks and pending ECOs. A shared source can represent several channels. Choose a compiled channel to narrow the occurrence.

In a managed project choose **Design → Constraint Manager → Physical**. Click a net name and **Ctrl+click** more names to inspect their combined membership. For a one-time check, open **Properties → Cross Probe View Settings**, choose **Select**, **Zoom** and a highlight mode, then right-click a net name and choose **Cross Probe**. **Shift+C** clears highlighting. A probe leaves the pending rule cell at its original address. Legacy projects can use editor probes without migration.

1. Use an unrouted board with the ECO already applied. Select components in order on the schematic. With Cross Select Mode off, choose **Tools → Select PCB Components** or right-click a part and choose **Part Actions → Select PCB Components**. Alternatively select directly on the board or in **PCB → Components**.
2. On the PCB choose **Tools → Component Placement → Reposition Selected Components**, **I, C** or **T, O, C**. Check the designator and progress. **Space** rotates, **L** changes sides and **Tab** opens placement properties. Click a clear destination for each part. The sequence checks collisions and connected copper. Retry a rejected position or cancel the entire preview with **Esc** or a right-click.
3. The final click applies the group in one undo step. Save the PCB to retain placement and orientation.

For automatic pickup enable Cross Select Mode and press **Ctrl+Shift+Y** in a design editor. A new schematic component selection starts placement on the open PCB. Use a marquee for a group. Pin and net transfer pauses until you toggle automatic pickup off. Keep automatic pickup off when building a group one click at a time.

## Trace a design

Open **Preferences → System → Design Insight** to choose what appears on hover and on **Alt+double-click**. Enable Document Tree before Document Preview in the same column. Hover a document icon to inspect its contents. On a schematic, inspect a sheet symbol, part, pin or wire and follow a row to its source. **Ctrl+Alt** during hover brings up the enabled tree without waiting. Press **Esc** to dismiss it. A link preview shows its address locally. Click the address or use **Hyperlink → Open URL** to send a valid web link to the system browser.

Use **View → Panels → Navigator** to filter by sheet, expand a component or net and follow a related object. Select **All** for the whole project. Back and Forward retrace navigation events. **Alt+click** on the sheet follows connectivity. To include a visible board, Alt+click in the panel or during **Interactive Navigation**. Right-click or press **Esc** to end that mode. Configure selection, zoom, dimming and the connective graph in **System → Navigation**. **Shift+C** clears the filter.

Press **J** to jump. Set a numbered mark with the pointer over the intended position, then recall it from **Location Marks**. Save the PCB to keep board marks. Sheet marks expire when you close the document. Choose **Physical** to find a compiled designator. **Ctrl+Shift+wheel** cycles repeated instances. Select **Editor** to edit the shared sheet. On the PCB, enter **?** in Net or String to browse targets.

Press **Shift+F** and pick a reference to find similar objects. Compare Current, Open and Project documents, or narrow a library search to its current definition. **Apply** updates your selection and filtering. **Cancel** discards subsequent changes to the dialog. Follow a result to work on that individual object. Use **Shift+C** to release a mask before editing unrelated objects.

## Move or reset preferences

Open the gear at startup or in a project. In the schematic or PCB editor, **T** then **P** returns to that editor’s last preferences page. Search by page or setting. An asterisk marks a page with pending changes.

- Select a page or click a category name and choose **Set To Defaults → Default (Page)** or **Default (Branch)**. **Default (All)** covers the whole dialog. Search never limits these resets. The launcher changes only the settings it shows. Resetting can clear local folder choices, template registrations and installed library references. The files, named layouts and saved credentials stay in place.
- Choose **Save → Save to file** to export your current draft without applying it. Browse or type an absolute path ending in `.cfprefs`. Choose a regular file outside linked folders. Copperfold asks before replacing a file. The file limit is 128 KiB.
- On the other workstation choose **Load → Load from file**. To transfer one page, choose **Apply none**, check that page and click **OK**. Checked pages replace pending edits to portable settings. The launcher shares only startup and advanced controls, document restoration, backup and local history. Open a project on both workstations for editor and panel settings.
- Review the starred pages. **Apply** saves the changes and keeps Preferences open. **OK** saves and closes. **Cancel** discards changes since the last Apply. If another session changed your settings, cancel and reopen before trying again.

The Copperfold file omits paths, templates, sheet title text, credentials, saved layouts, object placement defaults and project data. Check local folders before enabling automatic backups or global history. Copperfold reads its earlier local settings automatically. Altium DXPPrf files are unsupported.

## Configure selection and edge panning

Open **Preferences → Schematic → Graphical Editing** or **PCB Editor → General**. The settings apply separately to each editor across projects. Older local profiles start with both editors clearing on blank clicks and no Shift requirement. Project preferences files now use version 5. Loading versions 1 through 4 keeps your current popup and memory confirmation preferences. Loading versions 1 through 3 keeps your current navigation highlighting and hover settings. Versions 1 and 2 also preserve your mouse options.

- Turn off **Click Clears Selection** to keep the selection when you click empty space. A plain pick still replaces the previous selection. Shift-click adds or removes one member. Click the sole selected object again to deselect it.
- Turn on **Shift Click To Select**, choose **Primitives…**, then **All Off**. Check **Wire** on the schematic or **Track** on the PCB. Click **OK**, then **Apply**. Clicking a protected object or dragging it accidentally leaves it in place. Shift-click to select it first. You can still drag a selected member or its handles. Window selection, explicit commands and panel selections keep their own scope. Shift does not bypass a selection filter or unlock copper.
- The lists follow Copperfold's editable objects. **Graphic** groups sheet drawing shapes and images. **Text** includes sheet notes, frames and tables. **Parameter** includes custom component fields. Harness objects use their underlying bus or interface type. Pins belong to their component. On the PCB, component legends belong to **Component**, mounting holes to **Pad** and tuning patterns to **Track**. Keepouts follow their shape. Footprint artwork, individual board outline edges and other features without independent selection have no separate checkbox. Specialized property editors and caption groups retain their own selection rules.

During placement or movement, hold the pointer within 14 logical points of a canvas edge to pan. Move inward to stop. Use **Enable Auto Pan** to turn this off. Wheel bindings stay in **System → Mouse Wheel Configuration**. Step sizes accept mil or mm, with mil assumed for bare numbers. A jump covers at most 40% of the shorter view dimension, and a slow frame contributes at most 50 ms of motion.

- **Fixed Jump** uses Step Size, or Shift Step Size while Shift is held. Sheet speed ranges from 2 to 12 jumps per second. **Auto Pan ReCenter** makes one step and centers the logical cursor.
- PCB jumps run at 8 per second. **Shift Accelerate** ramps from the lower to the upper step over one second. **Shift Decelerate** starts at the upper step and ramps down. Release Shift to return to the starting speed. **Ballistic** varies with distance into the edge band. Shift gives the upper step.
- **Adaptive** defaults to 1200 physical pixels per second. Choose **Mils/Sec** to set a board distance per second. Copperfold estimates vacant space with a 96-point square at the pointer. If it misses component and via centers, track segment bounds and outline segment bounds, motion slows to one quarter.
- PCB **Re-Center** brings the board location under the pointer to the middle of the view. Both centering modes show an orange target without moving the operating system pointer. Check the preview before placing. Bring the pointer back inside the edge band’s inner boundary to resume ordinary movement.

## Select and recall objects

Use **Edit → Select**, **S** or the selection menu on the Active Bar. Drag a window from left to right for enclosure or right to left for crossing. To trace an irregular group choose **Lasso Select**, hold the left button, draw around whole objects and release. **Shift** adds to the selection. **X → Lasso Deselect** subtracts. **Esc** or right-click cancels. On a PCB, hold **Ctrl** at the start of a rectangle or lasso to pick pads. Start the ordinary rectangle in blank space. **Ctrl**-dragging the body of a selected fill copies it. With **ActiveRoute** open, **Ctrl**-drag selects the connections attached to enclosed pads. Press **Space** to switch to Polyline, click corners and press **Enter** or double-click to finish. Press **Space** again to continue freehand.

On the PCB, click again or press **Shift+Tab** over overlapping objects to cycle. Double-click to choose from a list. For a list on single click, enable **Display popup selection dialog** in **PCB Editor → General**. Use the Active Bar funnel or press **F11** with nothing selected to set the same Selection Filter. Power ports, net labels, ports and buses have separate switches. Sheet entries follow sheet symbols, arcs follow tracks and regions follow fills. Use **Types** in Properties to narrow a mixed selection and **Clear** beside it to recover the group.

Use **Edit → Selection Memory** or **Ctrl+Q**. Each open project keeps eight slots for schematic sources and another eight for the board. Slots expire when the project session ends. Choose the current sheet, open sheets or all project sheets before storing or recalling. Use digits **1–8** with these modifiers.

| Keys | Action |
| --- | --- |
| Ctrl + digit | Store the current selection |
| Shift + digit | Add to the slot |
| Alt + digit | Recall eligible objects |
| Shift + Alt + digit | Add recalled objects to the selection |
| Ctrl + Shift + digit | Apply the slot as a filter |

**Mask** dims and protects outsiders. **Select** picks the result and **Zoom** fits it in the active document. Turn off **Clear Existing** to include the existing filter results. Hidden, disabled, masked or missing members are skipped. Clear the filter with **Shift+C** or the lower **Clear** button, then recall again. The **Clear** button in a row erases that slot. **Lock** protects a slot from changes. Configure **Confirm Selection Memory Clear** separately on the two editing preferences pages. Store whole objects with stable IDs. Caption and wire segment selections and sheet decorations do not have separate memory entries.

## Find similar objects and reuse filters

1. On Power IO, press **Shift+F** or choose **Edit → Find Similar Objects**, then pick C1. You can also right-click a visible object and choose **Find Similar Objects**. Use the chooser for overlapping items. On a board you can pick a pad independently. A polygon must be on the active layer.
2. Keep **ObjectKind** on **Same**, enter `C*` beside **Designator**, and switch it to **Same**. The **\* ?** checkbox enables wildcards for edited text. Clear it for literal characters. **Different** requires a value on the candidate. **Any** ignores the row.
3. Check **Create Expression**. **Apply** previews and keeps the dialog open. **OK** applies and closes it. **Cancel** drops unapplied changes and keeps earlier applications. Turn off **Clear Existing** to accumulate a set. The expression describes only the current criteria.
4. Use **F12**, **View → Panels** or the status bar **Panels** to show the Filter. Try `IsPart And Designator Like 'J?'` and press **Enter**. **List Matches** shows the passing rows. Use **Shift+F12 → non-masked objects** to inspect them. **Shift+C**, **Clear Filter** on the canvas or applying empty text removes the filter. A valid expression with no matches still applies. An invalid draft leaves the last result active.
5. On the board, select object and layer checks or enter `(IsPad Or IsVia) And InNet('GND')`. **Builder** previews conditions. Change **And** to **Or** between the first two rows, select their numbers with Shift and press **Ctrl+Right** to group them. Use **Ctrl+Left** to remove brackets and **Ctrl+Up/Down** to reorder. **Helper** supports keyword search, double-click insertion and **Check Syntax**. **OK** in either tool just loads the draft.
6. Choose **Add To Favorites** to store the draft and highlighting options. **History** records applied expressions. Double-click a Manager row or choose **Apply Expression**, then apply in the panel. Right-click the expression for recent entries or press **Y** on the idle canvas. Favorites load for inspection. Examples in the Y menu run immediately. Each editor shares its local profile with its corresponding project library.

**Scope.** Find Similar can review closed project sheets through Messages. Choose a result to open it. In the schematic Filter, **Open Documents** and **Project Documents** both target only eligible open sheets in the active project. **Whole Library** permits review across definitions, with selection confined to the active item. Only addressable pin or footprint rows participate.

**Highlighting.** **Mask** mutes and protects outsiders. **Dim** leaves them editable. **Normal** leaves their appearance unchanged. Adjust the schematic mask in Filter or use **View Configuration → View Options → Mask and Dim Settings** on the board. The **[** and **]** keys darken and lighten Dim when idle. [Supported expressions and field limits](filter-expressions.md) include examples for comparing saved data with editor results.

## Revise a selection in SCH List or PCB List

Press **Shift+F12**, use **View → Panels** or open **Panels** on the status bar. The List and canvas share a selection. Start with **F12**, enter `IsPart And Designator Like 'C*'`, apply with Mask and choose **List Matches**. The default scope excludes masked rows. **All objects** shows them dimmed and protected. **Dim** alone leaves outsiders available. Click the scope links to change document or object type. A closed sheet is available for inspection. Open it to edit, and select objects in only one document per transaction.

1. Click a row number to pick an object or a cell to target an attribute. Drag or Shift-click for a range. Ctrl-click adds or removes individual cells. On Power IO select C1 through C3 in the Value column and Ctrl-click C2 to leave it unchanged. The two brighter cells are the edit targets. The dotted outline follows focus. Use the arrow keys and Page Up or Page Down to navigate. Right-click for selection expansion, zoom or Properties. A View double-click opens that object’s Properties.
2. Click **View** to enter **Edit**. Click the focused cell again, right-click **Edit**, or use **F2** or **Space**. Enter a value, then click outside or press **Enter**. Enter continues below a single cell. **Tab** advances across columns and **Esc** cancels the draft. Resolve any error or press Esc before continuing. **Ctrl+Z** undoes the entire committed set. **Ctrl+Y** reapplies it.
3. Editable cells are schematic component **Designator** and **Value**, net label **Name** and PCB track **Width (mm)**. Select all parts of a multipart component in the same document. Unlock protected objects and fields first. **F11** or **View → Panels → Properties** shows common fields on a selection. An asterisk in an empty mixed field is a placeholder. Type a replacement or use **…** for Smart Edit. The canvas context command **Properties** inspects the indicated object. **Properties of Selection** keeps the group.
4. Click a heading to sort, then again to reverse. Drag a heading to move it. Right-click **Choose Columns** to set **Automatic** (common attributes), **Show** or **Hide**. Change order with **Up** and **Down**. **OK** saves the layout locally per editor. Use **Default** then **OK** to restore it. Object or ID stays visible. A multi-sheet view always includes Document.

### Smart Edit

Choose **Smart Edit** on selected cells in one column. **Batch Replace** applies From/To pairs in order, replacing every occurrence. In a text cell, `{X=Y}{8=32}{7=31}` runs three substitutions. Prefix with a backslash to enter the braces literally. Other direct text is literal. On the **Formula** tab try `! + '_MEM'` on two designators. Check both proposed references before **OK** and review the ECO before sending changes to PCB. Use `Copy(!, 1, Length(!)-1) + 'X'` to replace the final character. Copy starts at one and counts Unicode characters. Use doubled apostrophes inside quotes. Designator and Value refer to original component fields. History keeps successful formulas separately from filter favorites.

Changing a track width can remove attached generated teardrops, including those imported from KiCad. Use **Tools → Teardrops** to regenerate them and check the resulting copper.

For widths, enter expressions directly or in Formula. Try `! + 1mil`, `Width * 2` or `sqrt(100)`. Bare widths and additive offsets use mm. Factors and divisors are scalars. Use parentheses for grouping. Expressions are limited to 4096 bytes and 32 nesting levels. Results must fit in 16 KiB. Duplicate references or a changed session invalidate the operation. Cancel, refresh the selection and retry.

### Copy and paste

**Copy Table** exports displayed rows and columns. **Copy** (**Ctrl+C** or **Ctrl+Insert**) and **Copy With Header** use the selection in displayed order. In Edit mode use **Paste** (**Ctrl+V** or **Shift+Insert**) for a matching contiguous rectangle without headings. Check the pairings, then confirm. Spreadsheet text is always literal.

For selected rows or disjoint rows with the same selected columns use **Smart Grid Paste** (**Ctrl+Shift+V** with List focus). Check Header Row. Automatic pairing uses unique matching headings. Without headers click a source column then a destination heading for each pair. Use **Undo Paste to Attribute** to remove the last pairing. **Choose Visible Columns** changes the destination preview. **Reset All** reads the clipboard again and restores initial columns. Read-only fields must match. Designator paired with Value also checks identity unless you explicitly choose to rename. Verify row IDs and order, especially when pasting without an identity column. Use one source column per destination and one line per selected object, up to 10,000 data rows, 128 columns and 4 MiB. If the clipboard is unavailable, recopy plain tab-separated text, focus List and retry.

For library items use the library editor and Filter (DC-492). Create new pins individually (DC-493). Use Copy Table in a spreadsheet for printing (DC-494), query children separately (DC-495), open closed sheets and use object Properties for additional supported fields (DC-496), and configure columns individually (DC-497). List has no multi-project scope. Use canvas editing for wire spans (DC-188).

## Reuse schematic objects and text

Select whole objects and use **Edit** or the canvas context menu. **Cut**, **Copy**, **Paste** and **Duplicate** use **Ctrl+X**, **Ctrl+C**, **Ctrl+V** and **Ctrl+R**. Paste once into any editable schematic of the same open project. Duplicate stamps the selection repeatedly on the current sheet. Click or press Enter to place, use Space or Shift+Space to turn, and finish with Esc or right-click. Each stamp has its own Undo. Canceling a destination after Cut leaves the cut undoable. For a sheet transfer that should preserve a PCB link, review the refactoring workflow before cutting. New copies have new identities. Review annotation and the ECO before updating the PCB.

Open **Preferences → Schematic → Graphical Editing** to change these options.

- **Clipboard Reference** asks for a click or Enter at the pickup point. Esc cancels before the clipboard or drawing changes. Without the prompt, a circuit shortcut picks up at the canvas cursor. A menu uses the leftmost then uppermost origin. **Object’s Electrical Hot Spot** moves this grip to the nearest selected electrical point.
- **Reset Parts Designators on Paste** produces unannotated references such as `R?`, overriding array increments for parts. Otherwise copied references can repeat. Run annotation before release.
- **Add Template to Clipboard** puts standalone SVG text on the system clipboard for a geometry Copy or Cut. Paste into a text editor, save as UTF-8 with an `.svg` extension and open in an SVG viewer. It includes selected artwork at sheet coordinates, page decoration and the title block layout, with private title fields cleared. Page artwork never becomes a pasted schematic object. With this option off, ordinary Copy puts a session marker on the clipboard. Keep the source project open for native reuse. X11 and Wayland clipboard ownership can end when the app exits unless a clipboard manager retained the text. Other systems can retain text longer. Clipboard managers cannot restore the native drawing after the session ends.

**Edit → Copy As Text** exports selected visible names, captions and sheet text in reading order. Click a visible component comment to copy it separately from the value. Comments follow the component automatically. Edit them in component Properties. Nontext items are skipped. A frame keeps its internal line breaks. Ordinary external plain text pasted on the canvas creates one editable frame. In a focused text field, ordinary clipboard commands work on that field.

Paste, Duplicate and Smart Paste check the whole connected wire for conflicting names, including ports and sheet entries. If a contact would short signals, move the preview to a compatible location or press Esc.

### Smart Paste

1. Copy a newline-separated list, a native selection, or ports or sheet entries for conversion. To add entries, select one destination sheet symbol **after** copying the source. Only the selected parent changes.
2. Choose **Edit → Smart Paste…** or press **Ctrl+Shift+V** on the schematic canvas. The List retains **Smart Grid Paste** with List focus. For vertical spacing on the canvas use **Edit → Align → Distribute Vertically**. Choose either the system text or the stored schematic types. Uncheck incompatible types. **Themselves** preserves supported whole objects. Use a conversion for ports and entries.
3. Choose a target. **By Location** keeps native offsets when possible. External lists, sorted rows and expanded buses use one grid step by default. Increase **Pitch (grids)** to separate dense rows. **Alpha-Numeric** puts D2 before D10. Try **Ports, Wires and Net Labels** with **Expand Buses** on `LEDS[7..0]`. Check the eight names and wire length. Group only contiguous, unpadded indices with a common prefix. For entries, choose **Same Side** to override source sides, then place along the chosen edge. Resize the sheet symbol first if needed.
4. For a grid, enable **Paste Array**. Positive spacing runs right and up. Negative spacing reverses an axis. **None** preserves identifiers. **Horizontal First** visits columns before rows, **Vertical First** visits rows before columns. Primary changes the last decimal suffix. For example, three columns and two rows of `D09` with step 1 produce D09 to D14. Remove Leading Zeroes starts at D9. Part values stay unchanged. Like-named labels may connect electrically.
5. Check Summary, then **OK** to float the group. At the cursor, check the contact mark and coordinates. Click or press Enter to commit as one undoable edit. Esc or right-click cancels. Recopy and retry if the project or sheet changed. Limit input to 1 MiB of plain text and 4096 generated objects. Frame text has a native 65536-byte limit.

This schematic command does not provide PCB Paste Special. Flat off-sheet connectors (DC-500), collapsible Notes (DC-318), external tables and images (DC-501), parts from text and library pin numbering (DC-502), and harness generation (DC-503) remain separate work.

## Menus and editor shortcuts

On an idle schematic or PCB, press **Alt** plus an underlined heading letter or use its plain popup key. Follow the underlined letters one at a time. Try **P, W** for Wire, **P, T** for Interactive Routing, **V, D** for Fit Document, **V, F** for Fit All Objects or **T, P** for editor Preferences. **S** opens Select and **Alt+S** opens Simulate on a schematic. **X, A** clears the selection. Arrow keys and Enter work in open menus. **Esc** backs out.

On a PCB, **U, U** opens Un-Route. Choose **A** for All, **N** for Net, **C** for Connection, **O** for Component or **R** for Room. All requires confirmation. Check the lock choice before changing a board with locked copper. For a single connection, pick a track, via or pad. Press **Esc** to leave the pick tool.

Use **View → Status Bar** for coordinates, grid, prompts and Panels. **View → Command Status** adds a separate strip for the current operation. **F1** shows local command guidance. During placement, **Shift+F1** lists the shortcuts for that stage. Click an available action or press **Esc** to dismiss the list while keeping the tool active. On the Active Bar, hold the placement group for one second or right-click to choose its face for the next use.

Open a project schematic or PCB. For a quick change, hold **Ctrl** while clicking **Place → Wire**, **Route → Interactive Routing** or another supported menu or Active Bar command. On a grouped tool, right-click to see its other commands. In **Edit Command**, click **Primary** or **Alternative** and press the combination, or open the adjacent list. The small **×** beside each list clears that assignment.

Check **Currently in use by** under both fields. If Wire takes **Shift+F**, **OK** removes that key from Find Similar Objects on schematics and saves immediately. Find Similar keeps its other shortcut. PCB assignments stay separate. **Cancel** or **Esc** discards the current edit. If a save fails, your last applied bindings still work. Resolve the write error and retry, or cancel and reopen Preferences to reload changes from another session.

- **Browse or restore.** Choose **View → Toolbars → Customize**, press **B** on an idle canvas and choose **Customize**, or double-click unused menu or toolbar space. Right-clicking that space also offers **Customize**. Filter **Commands**, select a command and choose **Edit**, or double-click its row here or in the shortcut list below the menu. **Restore command** previews the original caption, description, icon and both factory slots. Check any keys it will reclaim before **OK**. On the **Toolbars** tab select the shortcut table and choose **Restore** to reset all assignments for this editor.
- **Editable commands.** Both editors offer Find Similar Objects, Clear Filter, Cross Probe, Cross Select Mode and Reposition selected component in PCB. Schematics also offer Part, Wire, Manual Junction and Net Label. PCB adds Interactive Routing, Un-Route Net and Connected Copper. Other commands, including targeted probes, keep their existing controls.
- **Fixed keys.** Pick from the listed Ctrl, Shift or Ctrl+Shift letter combinations and available function keys (F6–F8, F10, F13–F24). Use the physical Ctrl key. File commands, clipboard, history, alignment, panel and view controls, search keys, Alt and system shortcuts have reservations. Plain letters including **P** then **P** retain their menu sequences. During a tool, press **Shift+F1** for its fixed actions. **Ctrl+W** during PCB routing still controls clearance boundaries.
- **Transfer.** With a project open, use the preference file steps above. Check **Schematic Shortcuts**, **PCB Shortcuts** or both. Review the tables before applying. Each selected table includes command definitions, menus, toolbar layouts and visibility for that editor. Earlier files without shortcut tables leave your keys and bars unchanged.

### Arrange commands

1. Right-click empty menu space and choose **Customize**, or press **B** and choose **Customize**. The live rows at the top show the editable parts of the bars. Select a command under **Commands**, then right-click an item to insert before it. Use **+** to append. Click a heading to open its children.
2. **Insert Link** shares caption, icon, description and shortcuts. **Insert Duplicate** adds an independent command under **Custom** with both shortcuts clear. **New** lets you select a built-in process. Drag from Commands to link. Drag an existing item to move it, hold **Ctrl** to duplicate or **Ctrl+Shift** to link. Press **Esc** to cancel the drag. Right-click **Begin Group** to toggle a separator before an item.
3. Choose **Insert Drop Down** on the menu row or inside a menu. Type a caption such as `&Inspect` for the letter I or `A && B` for a literal ampersand. A popup key opens that menu directly. It must be free across the editor's menus and commands. Outside Customize, **Ctrl+click** a supported item to change it.
4. On **Toolbars**, create, rename or duplicate a bar and use **Is Active** to show it. Duplicating a bar copies its arrangement and links its commands. Choose **Bar to use as Main Menu** to switch menus. Even with a blank main menu, **B → Customize** still works. Select a changed factory bar and choose **Restore** to recover just its arrangement and visibility.
5. Drag an item off its bar or choose **Delete** on the item to remove one occurrence. Deleting a definition from **Custom** removes every occurrence in this editor. Changes save after each accepted edit. Close ends customization.

Fixed menu sections, Quick Access and specialist tools retain their own controls. Use the built-in process and icon lists. External processes, scripts and bitmap files are unavailable.

## Find a part

The Components panel uses local definitions and independent catalogs. Your Altium Workspace credentials and managed libraries do not transfer.

| You have | What to do |
| --- | --- |
| A resistance and package | Search Components for `20k` or `4k7 0603`. Inspect the physical package, ratings and pin map. A red placeholder needs review through **Properties → Configure Generic**. |
| A manufacturer part number | Press **Enter** in Components to open **Manufacturer Part Search**. Datasheets.md can supply catalog results. Check which assets are actually present. A distributor listing alone does not supply a verified footprint. |
| A downloaded symbol and footprint | Choose **Components → Import Library Part → Import from File** for supported KiCad ZIPs and folders, including SnapMagic downloads. Review the pad mapping and artwork before placement. |
| A custom device | Choose **File → New → Component**. Create a single-unit symbol and footprint, set up optional bodies and simulation models, then check **Pin Mapping**. Choose **Save to Project**, followed by **Save All**. |

## Reuse a component and review purchasing

### Try a drawing on two copies of Power IO

Earlier downloads may use **Review Changes** where this guide says **Finish**. Use the guide bundled with your download for its controls.

1. In the first schematic, choose a generic polarized electrolytic capacitor in **Components**, then **Radial package from dimensions**. Try 470 µF, 25 V and a 10 mm case on 5 mm centers. Open **Review datasheet dimensions**. For practice enter document `RG`, revision `B`, drawing `Case C`, page 4, units mm and the row `height = 12 ± 0.5`. A person or agent reads the drawing and maps each row.
2. Choose **Preview dimensions** and check the 11.5 to 12.5 mm range and every retained default. Correct any errors and preview again. Choose **Use in draft**. Editing a mapped dimension detaches its source. Check polarity, pad numbers, hole size and clearance. Enable **Produce 3D / STEP model** and inspect the leads and body. This is an approximation. An attached STEP takes precedence on the board. Cancel to discard the draft or choose **Place** and click on the sheet. Right-click to end placement.
3. Open **Project → ActiveBOM**, select the new reference and choose **Add Part Choice**. Record the manufacturer, part number, drawing and ratings. Use **Add supplier offer** and check date, source, stock, currency, unit price, minimum and order multiple. Choose **Save choice**. Only use **Approve** after checking the drawing, ratings, pin mapping and mechanical fit. Check the board count and fitted variant before **Export order review**. Inspect warnings and totals. Choose **Save Part Choices · Symbol Library** to keep the decisions.
4. On the placed part choose **Configure Generic → Save new revision**. Choose a new `.cfrev` file. Saving alone leaves the instance unchanged. In the second copy, open **Components → Manage, create and import → Component revisions**. Type the folder path, choose **Refresh**, select the file and choose **Place**. Inspect the snapshot and place it unchanged. Ticking **I reviewed the value, ratings, dimensions and pin mapping** before placement triggers a local edit warning and omits the revision link and reusable candidates. Leave it unchecked. After placement, review the part independently in **Configure Generic** and check candidates, fit and approvals in **ActiveBOM**.
5. On that linked part, open **Configure Generic**, revise the rating and save a successor to a new file in the same folder. Cancel the local edit. Follow the update steps below. To compare one file directly, use **Configure Generic → Open revision**. Reopen the file to refresh the snapshot.

For related sizes, use **Tools → Footprints Batch Generator**. Add CSV files using the supplied templates, preview all rows and correct errors before generating. Choose a generated footprint under **Project variants** in the package editor. Generation alone leaves placed parts unchanged. For calculated chip and SOIC packages compare the density levels and review any overrides.

### Edit several reusable definitions

1. In **Components → Manage, create and import → Component revisions**, browse to a folder of `.cfrev` files. Select the latest file of each family with **Ctrl** or **Shift**, including any source of a model you want to reuse. Click **Edit** or right-click the selection and choose **Edit**. Earlier revisions can stay in the folder.
2. In **Component Editor**, show the parameters you need under **Required Models/Parameters**. Click a column heading to sort. Filter by text, separating alternatives with `|`. Select cells down one column using **Ctrl** or **Shift**. Double-click or press **Enter** to edit. Press **Enter** again or click away to fill the selection. **Esc** discards the current edit.
3. For example, copy **Power mW** from one resistor with **Ctrl+C**, filter to the recipients and paste with **Ctrl+V**. For several parameters, start on one cell and paste tab-separated values in visible column order. Numbers use the units in the headings. Zero means unspecified. **Cut** and **Delete** leave a blank that must be repaired for required fields.
4. Select the **Footprint** cells. Double-click a model in **Model Links**, drag it onto the selection, or search and press **Enter**. You can also copy and paste a footprint cell. Check the digest beside the name and inspect the preview. A model includes the complete package recipe. It must match the family and terminals.
5. Use **Ctrl+D** to make independent copies. **Ctrl+Shift+X/C/V** cut, copy and paste whole definitions within the editor. Paste always appends fresh families, even when another row has focus. **Ctrl+Delete** removes rows from this draft only. **Ctrl+Z/Y** undo and redo draft edits.
6. Choose **Validate**, then **Save**. Inspect the changes, including filtered rows, and destinations before **Confirm Save**. Only changed originals and new copies produce files. A copy starts at revision 1 without candidates. A successor retains reusable candidates only for identical sourcing requirements. Saving writes external files outside project undo. If a file changed, refresh and review the latest revisions before trying again.

### Update or replace schematic parts

**Tools → Item Manager** opens the last library folder used in the session. Use **Back** to select a different folder or **Rescan** to read new files. Check the instances to update. Clear a check or choose **Exclude** to skip one. Locked parts and locked components are unavailable. A review uses the scanned files until you rescan.

In **Tools → Update From Libraries**, scan the folder containing the original and one direct successor. Rescanning clears pending changes. Set the sheet and type scope. **Select unmodified updates** includes filtered rows in scope and skips local edits and missing originals. Choose **Next** to inspect individual references, hidden selections and local values, ratings and symbol modes to keep. **Restore linked r…** discards local differences without advancing the link. A repeated sheet definition changes every listed channel.

To substitute a different device, right-click the symbol and choose **Replace Component**, or use **Properties → General → Design Item ID → …**. Search project symbols and check the linked footprint. Remove generic filters to include candidates with missing or different specifications. Choose **OK**, check the proposed value and map each old pin to a distinct new pin. For example, on a two-pin resistor with reversed connections, map 1 → 2 and 2 → 1. Use unlocked single-part devices with equal pin counts and no hidden or shared pins. Check polarity, function and ratings independently. Replacement clears the old library link and requirements.

For either operation, choose **Finish** to validate without writing. Compare the models, pin and pad bindings, wire changes, ERC, purchasing effects and pending PCB changes. For each changed function or polarity, inspect the old and proposed pin, pad and net assignments before ticking the approval box for that device. Use **Back** to clear approvals and correct the proposal and **Finish** again, or **Cancel** to discard it. If the project changed, rescan and review again. **Apply Changes** commits the selection as one undoable schematic edit. Inspect **ActiveBOM** and **Review PCB ECO**. Board changes require separate execution. Check the result with **Save All** and reopen.

### Save purchasing decisions

Use **File → New → ActiveBOM Document** to save a production quantity, columns and named layouts. **Project → ActiveBOM** opens the existing document or lets you review choices without adding one. To reuse the layout in new projects, choose **Preferences → Data Management → Templates → Defaults → Add → From File → ActiveBOM Document**. Check the production quantity before accepting it.

**Export order review** uses production quantity and order minimums. The manufacturing BOM uses the project and the report’s own variant and layout, even with ActiveBOM open. Quantities there are per board.

Copperfold stores sourcing decisions in the project symbol library. Use a **Part Choice** for a reusable candidate or a **Manufacturer Link** for a project-only alternative. The receiving project must review its own pin and mechanical fit, approve the candidate and enter supplier observations. Quotes and approvals stay local.

Check the observation date, currency, board count and order multiples before exporting the order review. Refresh stock and prices manually. Copperfold places no orders. A different pinout or land pattern requires a design change and PCB review.

## Edit and synchronize

- **Wires.** To move a connected section, box-select it and drag a selected object. Dragging empty space begins another selection. With **Always Drag** enabled, hold **Ctrl** at pickup to reverse the mode. A red rejected preview means the proposed change would break the connection checks. Try including the attached labels and junctions.
- **Net labels.** Turn on **Preferences → Schematic → General → Enable in-place editing**. Select one label, pause and click its name again, or select it and press **F2**. Type to replace the selected name or use the arrow keys to edit part of it. **Enter** or a click outside applies the change. Correct an invalid name in the field or press **Esc** to discard it. Check **Properties → Net Name** for scope and case sensitivity before renaming an imported signal.
- **Power.** Power ports connect by exact global name. Keep distinct returns such as GND and AGND separate. A **PWR_FLAG** marks only its connected net as driven for the optional ERC check. It creates no board part.
- **Buses.** Open **Bus Demo/bus.cfproj** and trace `D[0..3]` from J1 to J2. The trunk carries indexed member names. Group aliases are unsupported.
- **Signal harnesses.** For unrelated scalar names, choose **Place → Harness → Signal Harness**. Enter the link, type and member list. Wire individual labeled members to the trunk. To reuse the type across a sheet boundary, select the trunk and choose **Edit Harness Connector → Use project harness**. Check matching ports and sheet entries separately. The connector lives on the trunk.
- **Reuse.** Press **Ctrl+R** to duplicate a selection repeatedly. Press **Esc** to stop. For another project, use **Edit → Design Reuse… → Create Snippet from selected objects**. Search for the snippet in Design Reuse, check its preview and place it from the same folder. The new copy is independent. A conflicting library definition blocks placement.
- **Channels.** Open the child sheet and select a physical tab to inspect a channel. Use **Editor** to revise the shared drawing. Preview the effects with **Design → Update PCB Document**.
- **Sheet graphics.** Use **Place → Text String** or **Place → Drawing Tools**. Select a text string and press **F2**. Press **Enter** to accept or **Esc** to cancel. Select a drawing on the sheet to edit it directly. Templates copy page settings and keep the destination sheet’s own title and revision.
- **Sheet numbers.** Choose **Tools → Annotation → Number Schematic Sheets**. Click a cell to focus it and click again to edit. Use Shift or Ctrl to select multiple cells, right-click **Edit**, and press **Enter** to fill the selection. Paste tab-separated values into a matching range. Changes stay in the dialog until **OK**.
- **Numbering order.** Use the arrow beside **Auto Sheet Number** or **Auto Document Number** to choose display, depth-first or breadth-first order. Close the choices and click the main button to apply. Use **Update Sheet Count** for all source sheets. **Automatic Sheet Numbering** also appears under **Project Options → Options**. With automatic numbering on, drag schematic rows in Projects in ascending project order to renumber them. Press **Esc** before dropping to cancel. The **System → Projects Panel** preference hides number badges independently of project positions.
- **Compiled numbers.** Choose **Tools → Annotation → Annotate Compiled Sheets** to override an occurrence by hierarchy path. Check a physical tab on the shared sheet. In title fields use `=SheetNumber`, `=SheetTotal` or `=DocumentNumber`. Printing includes each selected source once and keeps explicit numbers when you print a subset. Separate printed channels are still pending. Save All keeps related numbering changes together.
- **Engineering changes.** Choose **Design → Update PCB Document**. Validate the enabled changes and inspect each row before executing. Refresh the comparison after other edits. A successful ECO can still leave copper to repair. Check the nets and run DRC. Changing just one of several matching labels can split a net.

### Try the eight-channel example

Open **Channel Demo/controller.cfproj** and double-click **IO.cfsch**. Each physical tab shows the references for one occurrence of the source. Select **BankB_Zone4** and zoom in on the gate. Use **Editor** when you want to change the shared circuit.

![The eighth channel with physical references and the shared Editor tab](images/desktop/channel-demo.png)

Open **Interfaces.cfsch** and compare the four numbered signals with the four SPI lines. The two connector pairs are separate exercises. For a PCB transfer, validate and execute the 42 changes in a fresh copy. The new footprints will need placement and routing.

![SPI harness in the Interfaces sheet](images/desktop/spi-harness.png)

## Route and inspect the board

### Edit on the board

- Select the component body and press **F11**. White corner marks identify the component. If a pad or track wins the pick, double-click and choose **Component**. Use **General → Location** for X and Y, then **Apply Location**. Use **Cancel Location** to restore both fields. The lock covers location, rotation and layer together.
- **Search** filters the displayed properties. Clear it with the **×** in the field. **General** counts components, **Parameters** counts matching rows, and the footer counts selected objects. Use **Types** to isolate components in a mixed selection. Use the adjacent **Clear** to restore the original group before changing the selection or project.
- Choose **Place → Dimension → Linear**, pick two references and click to set the offset. **Tab** pauses the preview for Properties. Click **Resume** to continue. Select a placed dimension to move either arrow. The view can shift or zoom out to expose handles beside an open panel.
- Choose **Route → Interactive Diff Pair Length Tuning**. Press **Tab** to inspect the target and pattern, then **Resume**. **Shift+G** toggles the gauge while tuning or when a pattern is selected. **G** alone opens Snap Grid when the pattern is selected. **Esc** leaves pause, drops an active preview or exits the tool, one step at a time. Select a placed Trombone and hover its grips for the available drag operations. Hold **Ctrl** when picking up an end and drag across the run to move the pattern sideways.

### Route and check copper

On **Bus Demo**, choose **Route → Auto Route → All…**. If the preflight report appears, review it and choose **Continue to Auto Route All…**. Keep the default settings and click **Route All in Scope**. Inspect the preview and count remaining connections. **Esc** discards it. **Apply reviewed routes** accepts the proposed copper, which may be incomplete.

For manual routing use **Ctrl+W**. If a via refuses to move during Push or HugNPush, check **Allow Via Pushing** in Properties. It starts off. When no legal route is available the editor may retain the last valid preview. Try a different waypoint or layer.

Choose **Route → Un-Route → Room** and click the room or press **Enter** over it. **No** removes connections entirely inside it. **Yes** includes crossing routes as far as the next destination pads. Review locked routing separately. **Esc** cancels picking. Inspect junctions and arcs if the operation declines a path.

**Hatched copper.** Starting in 0.15.0 new native hatched polygons can add direct or thermal connections to same-net pads and vias between strokes. Older patterns keep their artwork by default. To opt in choose **Tools → Polygon Pours → Polygon Manager…**, select the polygon and enable **Automatic pad and via links**. Apply, repour and inspect the actual plotted copper. Check isolated lands, thermal spokes and nearby obstacles with DRC. Route missing connections and recheck. Imported KiCad zone windows keep their own behavior.

**Layer stacks.** Use **Design → Layer Stack Manager** to check physical layer order and via spans. Choose **Save to PCB** and save the board. The stack supports up to 64 copper layers including planes. Check the generated films and drill pairs separately. CAM electrical extraction and IPC-2581 export still require two layers.

**Enclosure fit.** In 0.15.0 choose **Place → 3D Body…** to add a STEP model independently of a component. Press **Tab** for placement settings, then resume and click to place. Press **Esc** to finish. Review changed links in **3D Models** and refresh deliberately. Press **3** from PCB layout and open **Checks → Component Clearance…**. Set the clearances and choose **Apply and Check**. Compare with **Check clearance by component boundary** enabled. Boxes can flag a conflict across an empty cavity. Check for missing bodies, exclusions and fallback geometry. Use **Reports → Measure 3D Objects** to investigate. Press **2** to return. Verify critical fits in a mechanical tool with a complete STEP export. Model checks use approximations and do not establish board penetration or exact tolerances. STEP exchange gives you a snapshot. There is no CoDesigner push or pull.

## Simulate a circuit

Copperfold runs ngspice. Verify terminal order, numerical units and any unsupported vendor syntax before trusting a result. A setup lives in a project-side `.cfsim` file. Save the waveform document separately as `.cfsdf` and lock a baseline before comparing revisions. Keep the project and the result files together. A compile mask scopes explicit validation and simulation. Manufacturing checks still see the entire design.

Press **F9** in **Filter/Filter.cfproj** for transient and frequency response plots. In **Relay/Relay.cfproj**, open **Channel.cfsch** to try a repeated circuit and a supply sweep. Virtual parts let you run these examples without footprints. Replace them with real devices before laying out a board.

For a simpler example, use **Generic RC/rc.cfproj** from the archive. Keep the bundled simulation folder beside the executable. Source builds need ngspice available on PATH. Check model terminal order and the reference node. A symbol or footprint can exist without a usable SPICE model.

Use **Simulate → Place Probe**, click a wire for voltage or a modeled pin for current, then press **F9**. An operating point gives individual readings. Choose a transient or AC analysis for a graph. Save the setup separately as an `.cfsim` file. Only supported model syntax can be imported.

## Check and release

In a Rules project, open the PCB and choose **Design → Rules → All Rules**. Select **Default Rule Set** and add a Width rule for ordinary routing. Select **+ Add Rule Set**, name the manufacturer and add its Width rule. A new rule starts at priority 1. Choose **Decrease Priority** to move it below the ordinary rule. The first enabled match supplies each bound independently. Leave cells unchecked to inherit. Click **Apply** and save the PCB.

In **Tools → Design Rule Check → Rule Sets to Check**, enable **Force Batch Check** for the manufacturer. Under **Rules to Check → Routing**, enable the applicable minimum and maximum Batch checks. **Run Design Rule Check** compares ordinary results with the manufacturer's own limits. Search Messages for `Force Checked` or filter by **Pass** in PCB Rules And Violations. Check each forced set for conflicting minimum and maximum widths even when a higher-priority ordinary rule masks one bound. A forced result has its own waiver and leaves routing and online checks unchanged. Reaching a positive stop limit leaves the run incomplete. Clear Force and save the PCB before deleting or replacing required members.

To reuse Width rules, select the set or Ctrl-click or Shift-click rules in the summary and choose **Export…**. Copperfold uses its own .cfwidth file. Each rule must specify net, class, component and layer, using explicit `null` for any unrestricted field. For **Import…**, browse to the file and click **Preview**. Review names, layers, scope and conflict choices. **All Rules** preserves grouping. To import into one target, select one source group. New groups start unforced. Confirm, review the draft, then click **Apply** or **Cancel**.

Deselect all PCB objects and open **Properties → Health Check**. Run **Check All** after edits. A shelved polygon can leave copper out of manufacturing files even when DRC passes. Match the polygon ID and location if names repeat. Click the issue to locate it. Use **Fix Issues…** and check only polygons you intend to restore. Inspect the repour and rerun DRC. Fabrication exports stay blocked while shelves remain, even if hidden in the panel. To include a separate count in the DRC report, enable **Create Report File → Report PCB Health Issues**.

Use **Project → Project Options → Error Reporting** to configure schematic findings.

When creating a project, **Constraint Management** enables **Design → Constraint Manager**. On the schematic, save the project constraints and review **Design → Update PCB Document**. Copperfold stores source constraints in the project manifest. On the PCB, **Save to PCB** applies edits to the board in memory. Save the PCB to keep them. Use **Physical** to inspect widths.

On the managed schematic's **Physical** tab, click a scope name to show **Values by Layer**. Enter each width separately. Ctrl+Q switches units. Parentheses indicate inheritance. Press Enter to commit a cell to the draft, Escape to cancel, or clear a local cell to inherit again. Width changes use the actual signal layers of the linked PCB.

Right-click a scope with custom widths and choose **Save as Constraint Set…**. Name the set and click **Create**. Ctrl-click additional scope names or Shift-click a range, then right-click **Select Constraint Set** and review the replacements. Use **Edit Set** for shared changes. Typing a value directly creates a local override even if the number matches the set. Comments stay on their own scopes. Use **Apply** to replace selected comments together.

**Not Selected** detaches a scope and keeps its widths. **Remove Width rule…** clears its link and local widths to inherit again. **Properties → Constraint Sets…** in the grid lists sets and lets you delete one while keeping its values on all subscribers. Save the schematic constraints, validate and execute the ECO, then inspect **Applicable Rules** on each affected PCB layer. Existing tracks keep their geometry. Rerun the width checks before release.

With the box clear, use schematic **Design → Source Rules** and PCB **Design → Rules**. The PCB dialog’s **Switch to Document View** changes presentation. **Migrate Project to Constraint Manager Flow** changes the project permanently. Save a separate copy before migration.

The packaged **Power IO** example uses **Design → Constraint Manager → Physical by Net**. On **Top Layer**, click **IO_IN** to inspect **Applicable Rules**. The untouched example inherits a 0.25 mm minimum width and 0.20 mm clearance. Its preferred and maximum widths are unset.

![Power IO width limits and clearance by net in micrometers](images/desktop/constraint-grid.png)

Both screenshots show an edited copy. To reproduce the values, return to **Physical by Net** and set the IO_IN preferred width to 400 and maximum to 500 on Top Layer. The clearance is inherited. The grid uses µm and **Applicable Rules** displays mm.

![Applicable Rules showing the selected width override and inherited clearance](images/desktop/applicable-rules.png)

For a reversible test on a fresh copy, set only the Top Layer **IO_IN** minimum to **360 µm**, click **Apply PCB Rules** and close the manager. Run **Tools → Design Rule Check → Run Design Rule Check** and review disabled or unavailable rules. Filter Messages by `width` and double-click either IO_IN violation. Expand the panel or scroll for details. Both tracks measure 0.25 mm against a 0.36 mm minimum. **Edit Rule** opens the constraints. On this test copy, remove the new override with **Remove Rule**, apply and rerun to verify inheritance. After edits rerun DRC to refresh stale results. **Waive Violation** records a reason against that finding. **Hide waived** changes visibility only. Use **Saved waivers** to revoke one.

Enable **Online DRC** in **Tools → Design Rule Check** and check **Manufacturing → Net Antennae** in the Online column. Choose **OK**. Wait for the live check to finish after each edit. Double-click a finding in Messages to inspect the open tip. Save the PCB to keep checker settings. Run again after reopening for current results.

For a separate batch check of marginal copper, open **Electrical → Un-Routed Net** in the PCB rules editor or Constraint Manager. Enable **Check for incomplete connections**, apply the rule and save the board. Run **Design Rule Check** with Un-Routed Net enabled in Batch. A report can identify a physically connected joint whose center misses the contact. Inspect its geometry before rerouting and confirm the new width. Run the check again after repairs.

A clean ERC or DRC result covers the enabled checks Copperfold implements. Review the rule coverage for your process, particularly when migrating constraints. Check all supplier requirements independently.

If the view is split, right-click a document tab and choose **Merge All**. In **Projects**, double-click **fabrication.cfoutjob**. Confirm the assembly variant, then scroll to **Output Container** if needed and choose **Generate content**. Inspect Gerber, NC drill, BOM and placement data together. Silkscreen is clipped at the board outline during Gerber export. Overhanging artwork can remain visible in the editor. Inspect the generated plots for readability and edge clearance.

## Print and prepare drawings

**From 0.9.0 onward**, open a schematic or PCB and choose **File → Print** or press **Ctrl+P**. Click a sheet name to preview it. Use the schematic checkboxes to choose which sheets to print. Choose **Export PDF…** and a new filename, or select a CUPS destination and copies before clicking **Print**. Windows uses a PDF viewer. Zoom in to check thin lines. Preview zoom leaves the print scale unchanged.

For a full-size PCB print in the 0.9.0 and 0.10.0 previews, select the layers and choose **1:1**. Check the printer driver for additional scaling.

### Try a drawing on Power IO

1. Open **Power IO/power_io.cfproj**. Choose **File → New → Draftsman Document**. Select **Board documentation** and click **OK**. Review the fabrication, assembly and parts sheets. For a blank A4 sheet instead, choose **[Default]** and use **Place → Board Assembly View**, then click on the paper.
2. On the assembly sheet, choose **Place → Linear Dimension**. Pick two features in one view, then click to position the line. Press **Esc** to leave placement, then drag the number to adjust the line’s offset.
3. Use **Save All** to keep the project manifest, PCB and drawing together. Reopen the project and double-click the drawing under **Source Documents**. Choose **File → Export to PDF** to export the active drawing. Check page orientation, dimensions, captions, drill keys and quantities. Section views show nominal stack construction.
4. After revising the PCB, open each affected drawing and choose **Tools → Import Changes From PCB**. The command shows the board filename in place of **PCB**. You can also right-click the sheet and choose the same command. Review the sheet and unresolved reference counts. **Apply** updates just this drawing in one undo step. **Cancel** or **Esc** leaves it unchanged. Older drawings may need an initial import. **Ctrl+S** saves the active drawing in its own `.cfdwf` file. Use **Save All** to keep the board changes too.

### Print controls

- **Schematics.** Use **File → Print Preview** or right-click the document in **Projects** and choose **Print Preview**. **Current Page** means the sheet you started from, even after browsing. Use **Pages From** for an inclusive range. With **All SCH Documents**, a shared child prints once. Choose **[Project Physical Documents]** to print each occurrence.
- **PCBs.** Open **Pages → Visibility** to choose layers for one composite. Clear the search before using **Layer Order**. Check the frontmost layer, **Show Holes** and **Mirror Layers**. On **General**, choose **Actual Size** and set **Scale** to 1×. If the artwork would clip, choose larger paper to keep that scale. **Fit On Page** can change physical dimensions.
- **Drawings.** **Ctrl+P** previews the current sheet. Choose **All Pages** or set both ends of **Pages From** to the same number for one sheet. Browsing leaves the range unchanged. Direct print settings are temporary. If the source changes, reload and check the settings again.

### Print and follow a repeated channel

Open the channel tab beside **Editor** and press **Ctrl+P**. Choose **[Project Physical Documents]** under **Data Source**. Check the full path before printing. **Current Page** returns to your opening channel. From the shared **Editor** or a project tree document, choose the occurrence from **Current Page…**. Changing the preview leaves the checkboxes alone. Each source remembers its own selection while the dialog stays open.

For repeatable publication, open the Output Job. In **Documentation Outputs → Add New Documentation Output → Schematic Prints**, choose a single file, **All SCH Documents** or **[Project Physical Documents]**. Double-click the row or use **Configure…**. Choose **Selected sheets in order** to remove pages or move them up or down. Check the preview, click **Apply**, enable the row for the desired output container and save the job. If a selected occurrence disappears, review the missing row before generating again.

**Drawings → Name Expansions** controls physical pages. **Designator** starts on. **Net Labels** includes power ports. **Ports and Sheet Entries** uses the compiled connection names. Shared supplies keep their common names, and ambiguous connections retain source text. **Sheet Number Parameter** uses the compiled number in the sheet field and title expressions. **Document Number Parameter** independently evaluates the document field in the channel. A literal document number stays unchanged. Without assigned numbers, the print range supplies page numbers and totals.

Choose **Reports → Automatic Cross References Settings…**, or right-click on blank schematic space and use **Sheet Actions**. In **Project Options → Options**, enable **Automatic Cross References** and choose which terminals to label. Set the format under **Preferences → Schematic → General** or clear **Follow Cross References settings in Preferences** to override it. Save the project to retain the applied format for unattended publication. On a flat Automatic project without sheet symbols, **Place → Off Sheet Connector** creates a separate group of connections between matching connectors. Use **Tab** during placement to change the name. Click once or press **Enter** to place each connector. Press **Esc** to finish.

Right-click a terminal and choose its **Jump to** destination under **Port Actions**, **Sheet Entry Actions** or **Off Sheet Actions**. In shared drawings the path identifies the occurrence. Use the eye beside **Cross Ref** in source Properties to hide or show that annotation. In a PDF, each blue reference links separately when its destination is included. An omitted sheet has no active link.

### Revise drawings

On the original Power IO assembly sheet, choose **Place → Linear Dimension**. Pick the top edge of the assembly outline away from the corners. Move onto empty paper to preview its length. Hover over the bottom edge to see the distance between the edges. Click that edge, then click to the left of the view. Check for **30 mm** regardless of view scale. Right-click to leave placement.

Select a dimension and drag a reference handle to another feature in the same view, or press **F11** and use **Pick feature**. Check older corner measurements after changing the outline. They can follow the overall board bounds. Repick them if the exact corner matters.

When **Out of date** appears, review and import the source changes for each affected drawing. **Broken** lists links across all sheets. Choose an entry to select the object and open Properties. Gray strokes show the previous measurement when available. A red cross marks a lost end. A new hole in exactly the same place still needs an explicit pick. Drag the square to the highlighted replacement and check the live value before releasing. Release on blank paper or press **Esc** to cancel. For overlapping features or an older drawing without handles, choose the feature by ID in Properties. Check the view and distinguish copper from the drill. Repair each missing end separately. **Delete** removes the selected annotation.

Choose **Place → Annotations → Center Mark** and click a highlighted drill outline. Press **Esc**, select the cross and press **F11**. Under **Style**, choose a thickness, line pattern and color. **Rotation** turns the cross counterclockwise on paper. The local thickness presets are **Thin** (0.18 mm), **Medium** (0.35 mm) and **Thick** (0.5 mm). Drag the center handle to another drill or use **Attachment → Pick feature**. If a drill disappears, repair the reference before publishing.

To move several objects, **Shift**-click them and choose **M → Move Selection by X, Y**. To move a component caption, hold **Ctrl** and drag it. Press **Space** during the drag to rotate it.

For a parts list, choose **Place → Bill Of Materials**. If rows overflow, select the first table and use **Reflow table across sheets** in Properties. Check the continuations. A missing or repeated row in a series can block even a single-page export.

To label several components from the same BOM row, choose **Place → Annotations → Callout**. Click the first component, click to position the numbered tag, then click the others. Right-click to finish the tag and again to leave placement. Select an existing callout and press **Space** to add a source. Select one of several leaders and press **Shift+Delete** to remove just that branch. **Delete** removes the entire callout. The drawing BOM numbers fitted parts only. If a source disappears, becomes unfitted or moves to another BOM row, inspect the row for each source in Properties. Select a source and drag its target or use **Pick feature**. Use **Delete Source** in Properties even if the leader has disappeared. Create separate callouts for different rows.

Print, PDF and graphics DXF check every sheet of the selected drawing, including sheets outside a print range. A job checks all drawings it includes. A preview can still show work that needs repair. Live output uses the current working project. Save All before publishing from a separate session.

In MCP, call `eda.documentation_get` and pass the unchanged book to `eda.documentation_set`. Set `expected_revision` to the returned project revision and `refresh_document` to the drawing ID. For the whole submitted book, omit `refresh_document` and set `refresh` to `true`. Submit edits separately before refreshing. MCP drawings PDF includes the entire book.

For one sheet per layer, select a fabrication view and set **Layer → All (for document template)**. Use **Tools → Save as Template** to save a local copy. In **New Document → Templates…**, set the document as default. Choose the layer groups when creating a drawing. The resulting pages follow the destination board. **View Side** controls the direction you look from. The All preview itself cannot be published.

In the Output Job, select **Folder Structure**. Enable the **Schematic Prints, PCB Prints and Draftsman** row and choose **Configure**. Under **Documentation Outputs**, enable **Draftsman PDF** and choose its **Configure…** button. Use checkboxes to include drawings and click a title to preview one. **Export PDF…** here exports the displayed drawing. Choose **Separate PDF per drawing** or leave it clear for a combined file, then **Apply to Job** and generate the job for the selected set.

### Keep fabrication and assembly settings separate

In **Projects**, right-click the project and choose **Add New to Project → Output Job File**. **File → New** also offers this command. Save As `Assembly.cfoutjob` or enter a relative name in an existing project subfolder. First save registers new files together with the project. After registration, **Ctrl+S** saves the active job. Open each file under **Settings → Output Job Files**. Switching tabs leaves both configurations unchanged. Profiles within a file share its save and history. Each profile retains its selected container. Use **Save As** to move the registration and leave the earlier file on disk. **Save Copy As** leaves the registration unchanged. The detached copy has the same ID and cannot serve as another job in this project.

Use **Add Existing to Project** for a compatible independent job. Review its layer, drawing, variant and report inputs. For a missing or incompatible file, use **Repair** and **Update File Path** to choose a project-local copy with matching identity. Check path and revision before applying. The registered revision and retained history supply a lower bound for the expected revision. For older projects with no revision record, check the revision against your own records. Other available jobs can still generate independently. Repair all registrations before release. If two files claim the same explicit profile ID, Copperfold marks both unavailable. A legacy profile with an implicit ID tied to its own document remains usable. Restore the original file to resolve the conflict.

For a retained local revision, choose **Restore to Editor** in the job's history to review the earlier settings as a new edit. Undo or save that file independently. **Revert to** replaces saved bytes and requires a clean project. For an archive older than the registered revision, use **Restore to Editor** and save after review.

Double-click **Bill of Materials** from **Add New Report Output → Bill of Materials → [Project]**. In Report Manager, choose grouping, designators and **Columns**. Under **General → Export Options**, choose PDF and browse to a local copy of the [editable JSON example](examples/assembly-bom.json). Use exact column names for `field` and the printed label for `heading`. The order in the file sets the print order. Project and variant follow the current design. Set the literal title and revision in the template.

The UTF-8 JSON file is limited to 16 KiB. Use `copperfold-bom-1`, a title of up to 64 characters, a revision of up to 24 and 2–16 distinct selected fields including Designators and Quantity. Unique headings can contain up to 32 characters. The template grid accepts 10,000 rows, 4,096 characters per cell and 4 MiB of cell data. Unsupported glyphs and oversized headers block publication. **Preview PDF** uses the draft settings. **Export** writes to an empty folder. **Cancel** discards settings and keeps exported files. **OK** accepts the snapshot. Save the job to keep it when the template moves or changes. **Reload** reads the local file again. After reopening, select the source when prompted. **Reset** restores the standard layout. A PDF container always uses PDF. The format choice controls direct export and Folder Structure output. CSV keeps the project's original column names.

For automation, replace the placeholders below with values from the latest query. Keep the JSON revision intact.

```sh
copperfold cli Board.cfproj outputs
copperfold cli Board.cfproj edit-outputs "$job_id" "$expected_revision" '{"action":"add","generator":"bom"}'
copperfold cli Board.cfproj export build "$job_id"
```

Read `result.files[].job_id` and `result.expected_revision`. A standalone edit saves automatically. When attached to a running editor, save there. The corresponding MCP tools are `eda.outputs_get`, `eda.outputs_edit` and `eda.outputs_generate`. Pass the document UUID as `job_id` and use the current project revision for changes and generation. Omitting the ID targets the original primary job, independent of editor focus. The primary must remain until all other jobs are removed. In a release data set, use profile IDs from each file's active or inactive profiles. Profile IDs must be unique across the project. The output manifest distinguishes the profile (`job_id`) and document (`job_file_id`). For an untouched first Fabrication job created by CLI or MCP, export to a new or empty directory. After configuring containers, check `container.directory` for the actual publication path.

### Publish an assembly book

**Requires Copperfold 0.10.0 or later.** Open the Output Job from Projects. A new job includes a Folder Structure and a release-managed PDF. For an older job choose **New / manage containers → Add PDF**. The selected container determines the available outputs and links.

1. Select the PDF. Add **Report → Bill of Materials** and **Documentation → Draftsman → All Draftsman Documents** if absent. Enable them in that order. Double-click a link number to change its position. Use **Configure** or **Alt+Enter** on a row to review its source. **Preview PDF** on the BOM shows the saved report choices.
2. Add **Schematic Prints** or **PCB Prints** as needed. Choose all sheets to include future additions or pick sheets in order. For a drawing extract, first select one drawing. Include every page of a continued table. Extracts carry a printed EXTRACT label in clear space along a sheet edge. Leave room for this label. Use **Add Page**, edit the page name and use the arrows to order pages and layers. Choose the paper, scale, color, mirror and holes separately for each PCB page. Copper is positive, including inner planes. Mask pages show openings. Use **Refresh** or **F5** to redraw the preview. **Apply** saves settings in the job. **Cancel** discards edits.
3. Match the Draftsman row's variant to each linked drawing. For different BOM and drawing populations choose **Choose variants separately for each output** and separate PDF files. Copperfold refuses a collated packet with inconsistent assembly populations to avoid ambiguous build instructions. After changing a drawing's variant or its source, open that drawing and use **Tools → Import Changes From PCB** (the board filename). Inspect the entire drawing, including sheets omitted from an extract. Repair missing targets and clipped views. Save All.
4. Double-click the PDF container or press **Ctrl+Shift+O**. Enter `Assembly.PDF` for a collated book or choose separate files for `Bill of Materials.pdf` and `Draftsman.pdf`. Separate mode groups all pages of each output. To give each file a custom name, use one collated container per output. Select a portable subfolder under the destination or leave it blank. Use `{ProjectName}` and `{ContainerName}` in the subfolder or collated filename. A separate-file subfolder can also use `{VariantName}` for a single population.
5. Check the proposed paths. Choose **Generate Content** or **F9**. Either management setting allows direct generation. A later run uses a revision directory to preserve previous results. Review the listed files and populations. A PDF by itself cannot satisfy release checks.

The PDF BOM uses the report's columns, groups and filters. It wraps long values, repeats headings and chooses landscape A4 or A3. Select fewer columns for a narrower print. Empty reports, blank pages and unsupported characters in printed text block export. The bundled fonts are Ubuntu and Hack. For direct prints, **Ctrl+P** uses separate session settings. The older Folder Structure documentation group retains its own selection and splitting controls.

## Release locally

**Requires Copperfold 0.10.0 or later.** Open an Output Job. Select a Folder Structure or PDF container and set **Release Managed** for each container to include. Direct generation also works for manually managed containers.

1. Under **Validation Outputs**, add Electrical Rules Check or Design Rules Check. Each assigned job runs every check it defines, even if the report is disabled. Enable the row to write a JSON report. Remove the row to remove that check from the job. An unchecked result means that coverage is missing.
2. For additional material, choose **Add New PostProcess Output → Copy Files → Configure**. Add literal project-relative paths such as `notes/assembly.txt`. Enable the row in a managed folder. The release preserves those paths in both the output and source snapshot. Save All. In a Git project, commit the selected project files including the additional material.
3. With a schematic or PCB active choose **Project → Project Releaser**, or right-click the project and choose **Project Releaser**. Choose Folder or Zip and a new destination. Check the required Sources list, enable the desired data sets and assign their jobs. Assembly uses the population shown on the data set. Fabrication and Custom use the base design. Use `[ProjectName]` in destination names and `[VariantName]` in child names. Match each Draftsman document to the assigned population.
4. Choose **Prepare**. Assigned checks use the saved project ERC reporting modes and whole-board Batch DRC settings. The population controls output generation. It does not scope electrical checks. **No Report** suppresses the corresponding ERC diagnostics. Errors, fatal findings and incomplete required checks block release. DRC waivers remain visible for review and cannot suppress a release error. PCB Health reports shelved polygons separately. Unsafe physical output stays blocked. Pending ECO rows are a warning in Project Releaser and block tagged **Release Project**.
5. Use **Stop** or Escape during preparation. After a failure, fix the source and save it. **Output Jobs…** opens the editor. Return through the project context menu to resume setup. Prepare again after any change. At **Review Data**, expand a group to see check status and file counts. **Check details** shows saved policy, limits and control coverage. Forced row indices refer to the zero-based priority order in `rules`. **Ready** identifies staged files. **Details** shows the full relative path, type, size and SHA-256. Use **View**, the row context menu or double-click for a text or hex preview. **Cancel → Discard** returns to configuration. **Keep reviewing** preserves the staging area.
6. Choose **Release · Publish Folder** or **Release · Pack Data**. **Prepare & Explore** and **Prepare & Pack** skip interactive review and publish after the same checks. Follow **Output Folder** or **Packed File** on the Execution Report to open the folder or archive’s parent. **Saved** means the file was delivered. Check **unchecked**, warnings, missing model placeholders and pending ECOs separately. Inspect the generated layers and drill registration independently before manufacturing. Keep the whole package private if the design is sensitive. It includes native sources. This workflow is local and places no orders.

For a disposable example outside Git, run these commands from the repository root.

```sh
work=$(mktemp -d)
cargo run --locked -p eda-engine --example release_reference -- fixtures/power_io_routed/power_io.edaproj "$work/tutorial" > "$work/config.json"
cargo build --locked -p copperfold
bin="$PWD/target/debug/copperfold"
"$bin" cli "$work/tutorial/power_io.edaproj" local-release "$(cat "$work/config.json")" > "$work/execution.json"
```

The CLI publishes without interactive review. For staged MCP use `eda.release_prepare` with that JSON as `config`, then `eda.release_inspect` with the returned `token` and optional relative `path`. Use the same token for `eda.release_publish` or `eda.release_cancel`. Supply `expected_revision` on each request. One preparation is retained per project session. A new preparation replaces the previous one. Save the final response separately for the actual destination, stages, bypass choice and operation digest. Desktop execution details last until Close.

### Reproduce a local delivery

Use a trusted copy of the same Copperfold binary and environment. For development builds keep the executable, record `sha256sum "$bin"`, the source commit (`git rev-parse HEAD`), local changes, locked dependencies and toolchain separately. The generator version in `release.json` alone cannot distinguish pre-release builds. Keep any Git information for the **design** separate from the build record.

Work on a disposable copy outside Git. For ZIP, extract a trusted archive into an empty folder first. Check the actual tree before opening the project. For example, the following Python 3 commands verify the example folder, including missing, extra, duplicate and changed entries, then print a new configuration. Point `packet` at a different extracted root to check another delivery. Do not execute files or commands supplied in a package. Check the project and recipe independently before running the CLI.

```sh
packet="$work/tutorial/releases/Power IO"
python3 - "$packet" "$work/replay.zip" > "$work/replay.json" <<'PY'
import hashlib, json, pathlib, sys
root = pathlib.Path(sys.argv[1])
paths = list(root.rglob("*"))
if root.is_symlink() or any(p.is_symlink() or not (p.is_file() or p.is_dir()) for p in paths):
    raise SystemExit("Unexpected link or special file")
inv = json.loads((root / "release.json").read_bytes())
actual = sorted((p.relative_to(root).as_posix(), p.stat().st_size,
                 hashlib.sha256(p.read_bytes()).hexdigest())
                for p in paths if p.is_file() and p != root / "release.json")
expected = sorted((f["path"], f["size"], f["sha256"]) for f in inv["files"])
if actual != expected:
    raise SystemExit("File inventory differs")
print(json.dumps(dict(sources=inv["recipe"]["sources"], sets=inv["recipe"]["sets"],
                      destination=sys.argv[2], zip=True)))
print("Inspect source directory and project:", repr(inv["sources"]), repr(inv["manifest"]), file=sys.stderr)
PY
cat "$work/replay.json"
```

The top-level `sources` is the resolved source folder, `manifest` the project filename. Copy only this folder with all its contents to a fresh location. Preserve filenames. The two fields inside `recipe` retain the original source pattern and enabled sets including child patterns, population IDs and job profile IDs. Keep the job documents, copied files and check settings from the snapshot. Supply a new absolute `destination` and `zip` boolean. For a folder use `false` and a new directory name. In the example, move the original out of the way and run the reviewed configuration.

```sh
cp -R "$packet/Sources" "$work/recovered"
mv "$work/tutorial" "$work/original"
"$bin" cli "$work/recovered/power_io.edaproj" local-release "$(cat "$work/replay.json")" > "$work/replay-execution.json"
mkdir "$work/extracted"
unzip -q "$work/replay.zip" -d "$work/extracted"
diff -qr "$work/original/releases/Power IO" "$work/extracted"
```

Compare the full tree, including `release.json`. Replaying a Git-backed source snapshot outside its repository loses `commit` and `branch` in that file. Inspect any other difference. Repeat with another destination and compare same-provenance ZIP files using `cmp`. The execution report’s `payload_sha256` covers the sorted list of delivered paths, lengths and hashes including the inventory. Its `digest` also depends on the operation settings. The inventory excludes itself. Matching hashes can detect differences but cannot authenticate the sender or qualify a board for manufacture.

## Work with others

**Files changed outside Copperfold.** Choose **Tools → Preferences → System → General**. The default **Ask User** with **Only If Document Is Modified** checked reloads a clean project automatically. Clear the checkbox to review every change. **Never** leaves reload to you. Use **Files changed · Reload…** in Projects even without Git. Finish or cancel pending edits first, including edits in other tabs.

Reload replaces the whole project and clears undo and redo. Even **Always** asks before clearing history or replacing unsaved work. **Keep Editor** leaves saving blocked so you can inspect the differences. **Back Up Edits & Reload** saves your edits and attachments in a separate project under `.eda/recovery`. Open the project at the reported path to recover those edits. This preference stays on this workstation.

If Save All stops partway, preserve the files and fix the write error. Retry Save All in the same session. After a restart, use `copperfold recover prior-copy` to restore the verified pre-save files in a new directory. Unsaved edits may have been lost.

**Project → History & Version Control** uses your installed Git and local working tree. Save All before committing. Use **Show History** to compare a project commit with your editor. **Restore revision** requires clean project files and a clean editor. Review the restored design, then undo, redo or save explicitly.

**Compare two versions of a file.** In the 0.16 development build choose **View → Panels → Storage Manager** or **Compare two file revisions** in Show History. Select the file, then Ctrl-click two entries in the combined list. Use Shift or drag for a range. Right-click the pair and choose **Compare**. In Classic View select both versions in one pane. Both panes include Document and Last Saved Contents. Double-click a single entry to keep a separate read-only snapshot in Differences. Return to Storage Manager for another. Use **F5** to refresh and reselect.

**Differences** puts the newer timeline entry on the left. For a Git commit and a local save within the same second, check the native revision numbers and any order warning. Hover the headers for revision details. Select a category or an object, zoom with **+** or **−**, then **Fit All** to reset. Check object properties even if the preview looks unchanged. The preview simplifies geometry and a single local save can lack the original libraries. Check manufactured output separately. **Revert to** replaces the saved document and archives the prior version. **Restore to Editor** loads a native backup as an undoable edit.

**Share an object reference locally.** Select a changed object and hover **Copy Review Reference** to check its source. Copy it, then in the same project use **Storage Manager → Open Review Reference** and paste. The original appears alongside the current counterpart if it still exists. A successful lookup hides Storage Manager. Choose **Storage Manager** in Differences to return to the same file selection, then **Differences** to reopen the review. This requires a retained local version or local Git commit with its project files. No files are fetched. This reference holds no comment or assignment. Shared threads and simultaneous managed editing are unavailable.

**Resolve a Git conflict.** In **Commit** choose **Compare Stages** to inspect ours and theirs. If the conflict changes, use **Refresh** and review both stages again. Return to conflicts, choose **Use ours** or **Use theirs**, then confirm. Copperfold saves the working file and separate copies under `ours` and `theirs` in the reported `.eda/conflicts` folder before staging the whole file. Review remaining conflicts and unrelated staged work in Git. Complete or abort the merge there, then reload the project.

An MCP client can attach to the same project session as the desktop. Review changes on screen and use ordinary Undo when needed. If a client reports a stale revision, read the latest design before retrying the edit.

For scripts upgrading to 0.14.0, compare with `eda.library_compare_revision` before `eda.library_use_revision`. Include the exact entry and placement or edit target in both requests. For batches and mapped replacements, use `eda.library_preview_updates` before `eda.library_apply_updates` with the identical plan. Pass the returned `review` and use `project_revision` as `expected_revision` in the same MCP process. Repeat the comparison or preview after changes, reconnection or an apply attempt. A new batch preview supersedes the old one even if it fails.

## Report a difference

Use the [workflow dashboard](https://jcalcote.github.io/copperfold/progress/) to find a task and choose **Report a discrepancy**. Include the Copperfold version, OS, expected interaction, actual result and steps using a disposable example. Please omit credentials, confidential designs and proprietary assets.

### Change one assembly channel

[Assembly variants](specs/assembly-variants.md) · [Reference scope](specs/016-m05.md) · 2026-12-27

1. Open **Project → Variants** and select or add a named variant. Find the physical designator and check its source path. Choose **Not Fitted** from the cell menu. Double-click the designator to inspect the physical schematic tab.
2. Use **Part Actions → Toggle Fitted/Not Fitted** on the component under the pointer. For a selected set use the **Variant Active Bar**. Review the listed targets before applying. To share settings, open **Groups → Add Group**, choose the source, then **Add Option**. Edit its member cells and assign that option on the group row under **Variants**.
3. Expand **Parameter** for a comment or descriptive field. **Set** accepts a blank. **Reset to Inherited** removes the edit. An alternate needs ActiveBOM approval for the effective value, exact symbol, footprint and terminal map.
4. Press Ctrl+S in Variant Management. The inspection choice survives reopening. Check the OutJob selection separately and generate the variant report to inspect individual occurrences alongside grouped BOM quantities.
