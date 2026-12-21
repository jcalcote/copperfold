# Check a board before release

## Assign probe sites

Open the PCB and choose **Tools → Testpoint Manager**. Choose Fabrication or Assembly and a face. Select a net and choose **Assign Net**, or filter the list and use **Assign Listed**. Clear uses the same scope. Changes apply immediately and can be undone after closing. A pad or via assigned on both faces counts once toward a physical site requirement.

Review missing and illegal sites separately. Expand a net by selecting its row, then use **Locate** to inspect a site on the PCB. Check mask openings, via tenting and component-side probe permission in Properties. A site can become illegal after a board edit. An assembly assignment still needs a physical access review.

Use **File → Fabrication Outputs** or **Assembly Outputs → Test Point Report** to filter assignments by face or text and save the displayed CSV to a new file. The corresponding output job uses both faces, mm and board origin. The IPC-D-356A job includes all electrical sites independently of probe assignments. Keep unconnected pads included for the most complete comparison. Use matching origins for separately generated plots and IPC files.

## Compare exported films

1. Choose **File → New → CAM Document**. Under **File → Import → Quick Load**, choose the folder containing the Gerber, drill and optional IPC files. Detect, inspect the preview and apply. To add a reference later, use **File → Import → Netlist**. Only one .ipc reference is allowed.
2. Verify **Tables → Layers**, **Layers Order** and **Layers Sets**. Check that the folder includes the intended films and drill programs. Extraction uses the loaded snapshot, including hidden layers. Use **Refresh from disk** after changing files. A failed load preserves the previous snapshot. Successful refresh clears results.
3. Choose **Tools → Netlist → Extract**. The **Nets** list shows anonymous connected groups. Expand a group to locate its members. Press **Shift+N** to query visible copper repeatedly, **Q** for individual features and **Esc** to stop.
4. Choose **Tools → Netlist → Compare**, or **Analysis → PCB Design Check/Fix** for read-only registration and electrical checks. Locate a finding by button or double-click. Expand IPC terminals to inspect the reference. Save the comparison to a new Netlist-Compare.rpt. Names map in memory only.

An open splits a reference net across groups. A short joins distinct nets in one group. Each unconnected terminal stands alone. Missing or extra flashes, hits or groups leave the result incomplete, including intentionally omitted unconnected sites. Registration checks cover endpoint flashes and drill tools. The additional IPC comparison cannot certify fabrication, clearance, net names, expected file completeness or an identical revision.

### Supported comparison

Use Copperfold CUST 0 IPC-D-356A, two copper foils, positive flashes, circular strokes and round through drills. Each input contributes half a coordinate tick to terminal matching. Tool dimensions use their own decimal precision, capped at the coarsest supported output grid. A loaded profile must be a single closed contour enclosing every copper and drill feature. Without one, board edges and cutouts are unchecked. Copper connectivity uses the plotted geometry, with actual bores removed and plated walls linked. Extraction checks inner and outer polygon approximations and declines ambiguous results. Regions, clear copper, slots and blind or buried holes are unsupported. Limits include ±500 mm, 512 combined copper and drill features, bounded polygon work and 2,048 IPC records including aliases.

### Command line

```sh
copperfold cam ./films
copperfold cam check ./films
```

The first command reports layer data and registration issues. The second emits JSON with the reference, registration issues, extraction and comparison. Read the error and comparison status even when the command exits successfully. A null comparison means opens and shorts were unchecked. Coordinates are in picometres. Each group member is a zero-based layer and feature pair in the first command’s output. The comparison lists reference terminal indices per group, split net names, shorted group indices and individual findings.
