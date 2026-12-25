# Mechanical integration

Development build for 0.3.0 · 2026-12-14

## Inspect a PCB

In the PCB document use **View → 3D Layout Mode** or **3**. **2** returns to 2D. Hold Shift over a board location to anchor the directional sphere on the top board plane. Move to its center for free rotation, horizontal or vertical arrow for one axis, or rim for roll. Hold the right button and drag. If that point lies outside the board bounds or the view is edge-on, the center is used. Left drag always rotates about the center. Right drag pans. Roll the wheel to pan vertically or hold Shift to pan horizontally. Ctrl+wheel, Ctrl+right drag vertically and Page Up/Down zoom around the cursor. Hold Shift with the Page keys for fine steps. Use **Fit** or Ctrl+Page Down to recenter. Ctrl+F flips the 3D view. The toolbar projection selector displays **Orthographic** or **Perspective**. At the same shallow angle [orthographic](../verification/pcb-views/orthographic.png) keeps parallel edges parallel, while [perspective](../verification/pcb-views/perspective.png) makes distant objects appear smaller. Altium documents the choices without specifying a factory projection on its controls page. Copperfold starts with orthographic projection at an isometric angle. Projection and orientation are independent. Projection survives orientation changes and switching between 2D and 3D in the current session.

Normal 2 and 3 switches keep the two cameras independent. Ctrl+Alt+2 and Ctrl+Alt+3 transfer center and scale. The current flat editor uses a top view, so the transferred view normalizes to top and falls back to board center for edge-on or off-board pivots. L opens Layers & Colors. Ctrl+D opens View Options. Use **View → Panels → View Configuration** for the same panel. General Settings switches between 2D and 3D. Projection and body visibility share the viewer state.

### Standard angles

Open **View → 3D View Control** or **Views** in the 3D toolbar. A preset resets pan and fits the board. With Perspective enabled the isometric preset supplies the same camera angles while retaining perspective foreshortening. Use Orthographic for equal axis lengths. Turn Num Lock on for keypad shortcuts.

| Number row | Numeric keypad | Orientation |
|---|---|---|
| 0 | Num 1 | Top |
| | Ctrl+Num 1 | Bottom |
| | Num 3 / Ctrl+Num 3 | Left / right |
| | Num 7 / Ctrl+Num 7 | Front / back |
| | Num 0 / Ctrl+Num 0 | Isometric / flipped |
| 9 | Num 9 | Top rotated 90° |
| 8 | | Orthogonal rotation, snapping to the closest principal face and quarter-turn roll |

Num 4/6 rotate horizontally and Num 8/2 vertically by 30° by default. Add Ctrl to pan by 500 mil (12.7 mm). Set both steps in **Preferences → PCB Editor → General**. Number-row 2 returns to layout. The exact snapping rule, initial angle and fit behavior are Copperfold choices. See [T09 controls and references](retro-t09-views.md) for the 2026-12-22 review.

**Layers** controls substrate, copper, solder mask, silk and bodies. Its footer identifies the active renderer and graphics adapter. A software Vulkan adapter still uses the CPU. **Shift+Z** toggles bodies. The board uses the current outline including concavities, circular bores, vias, mounting holes and plated slots. Layer surfaces use small visual separations. Pours and artwork are derived from the current PCB. A copper void leaves substrate in place. General internal milled contours, plating thickness, inner layers, exact material colors and stackup editing remain open.

Click a body or use **Components** to select a reference. Missing bodies can be selected in **Checks**. The yellow marker shows the footprint origin. The assembly selector excludes parts marked not fitted. Visibility affects inspection only. The initial viewer uses the base design. CLI and MCP use the output job variant.

## Measure in 3D

**Reports → Measure 3D Objects** finds the shortest distance between two rendered body surfaces. Hover, then click or press Enter. Hold Ctrl while picking to restrict either selection to one connected planar face. The first pick reports offsets relative to the mounting plane and perimeter. The second shows the shortest segment and axis distances. A pick selects a surface, so the witness can be far from your cursor. These are tessellated distances. A positive distance cannot rule out one solid enclosing another.

Use **Tools → 3D Body Placement → Measure Distances** to nominate a model and pick highlighted mesh vertices. For arbitrary visible points use **Points** or Ctrl+M. Q switches overlay units, Ctrl+C copies the result in both units, Shift+C clears the active measurement and double-click in **Messages** restores a result. Right-click or Escape ends measurement. Changing the assembly invalidates old picks. See [T08](retro-t08-mechanical.md) for references and limits.

## Attach and align

In **File → New → Component → 3D Body** or the selected PCB component's **3D Body** window, choose **Load STEP**. Choose a STEP or STP file. Legacy non-UTF-8 model bytes remain embedded and use faceted solid exchange. Inspect the preview, adjust XYZ offsets in millimetres and XYZ rotations in degrees. Gold crosses show pad centers. Pick a point on the surface to select the nearest mesh vertex and snap its XY to a numbered pad. Shift+click a second vertex for the midpoint. Seat vertex adjusts Z independently. Center XY aligns the model bounds to the footprint origin. Center on pads uses the midpoint of pad-center extremes. Seat lowest face moves the lowest vertex to the mounting plane. Check leads and standoffs manually, especially on through-hole parts.

On the PCB, **Apply to Footprint** changes all instances of this footprint identity. **Revert ALL bodies to library on Apply** restores the recorded source when available. A source lost in an earlier build cannot be reconstructed automatically. Close or press Escape before applying to discard the draft. Project Undo reverses applied edits. Use **Save All**. In the Component Editor use the existing draft and copy rules. STEP takes precedence over primitive bodies. Imported KiCad package placement and a single associated LibrePCB STEP per footprint are consumed when available. Verify the package and orientation. Shared names alone never trigger automatic attachment.

## Check and export

In **Checks**, set substrate thickness (default 1.6 mm), maximum mounted height and minimum body clearance. Apply the rules. Zero disables a height or spacing limit. Overlapping axis-aligned bounding boxes still trigger a possible conflict. Height is measured outward from the appropriate board face. Missing models, component envelopes and concave geometry limit coverage. These are screening checks separate from electrical DRC.

Use **File → Export → STEP 3D** or **Export STEP** in the viewer. The board and successfully modeled fitted components are included. Copper, mask and silk are display layers. The board has polygonal drill boundaries. Eligible unscaled single-product STEP geometry is embedded with assembly placements. Nested and scaled models and custom primitives can produce faceted solids. Check missing and faceted counts before relying on the exchange. A successful export alone gives no guarantee of fit.

Commands use the shared project session. Choose a new filename for desktop and CLI export. Both refuse to replace existing files. The viewer exports its selected variant even when Shift+Z hides bodies globally. A body individually hidden using Show stays out of the assembly. An unavailable alternate is reported as missing. Verify milled contours and blind bores separately. A CLI edit attached to a visible session remains dirty until saved.

```text
copperfold cli project.edaproj step-attach R1 resistor.step
copperfold cli project.edaproj mechanical
copperfold cli project.edaproj step-export assembly.step
```

The read-only MCP tool `eda.mechanical_report` returns coverage grouped by package, per-reference bounds, rules and potential conflicts. Agent-side alignment editing and STEP file output through dedicated MCP tools remain open.

## Public reference and differences

Consulted on 2026-12-14. Altium documents [3D bodies](https://www.altium.com/documentation/altium-designer/pcb/3d-bodies), [precise alignment](https://www.altium.com/documentation/knowledge-base/altium-designer/position-3d-body-model-precisely-in-pcb-footprint-library), [3D navigation](https://www.altium.com/documentation/altium-designer/pcb/3d-view), [measurement](https://www.altium.com/documentation/altium-designer/pcb/measuring-distances), [height and clearance](https://www.altium.com/documentation/knowledge-base/altium-designer/understanding-component-height-vs-3d-body-height-in-altium-designer) and [mechanical exchange](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/mechanical-data-import-export).

Copperfold uses a compact viewer toolbar, a board-plane pivot, an additional center-based left-drag orbit gesture, vertex alignment and embedded files. Face-to-face alignment, external links, precise collision solver, export options dialog and full interactive equivalence remain unverified or deferred. No licensed Altium session was used.

### Generated generic bodies · 2026-12-18

[Physical packages](parametric-packaging.md#generated-package-bodies--p3) share local case and terminal solids between preview, board rendering, mechanical checks and STEP export. Z = 0 is the mounting face and positive Z points away from the board. Standalone AP214 export retains this frame. Board export applies side, rotation and position. Bounding boxes include tails and can overreport opposite-side conflicts. Explicit STEP overrides retain their own placement. The PCB 3D Body panel offers standalone Save STEP for generated models without an override.

### Generated model review · 2026-12-22

[W02 contract and references](retro-w02-bodies.md). On the PCB press 3, open Components, type a designator and select a row. The popup stays open while editing the filter or toggling Missing models only. Escape dismisses the popup. Clear the missing-only filter to find generated models. Select **3D Body…** and **Save STEP…** to export the generated model in package coordinates. Use a new filename even when the system offers Replace. The feedback applies to the current attempt. Cancel clears it. Changing the previewed package invalidates the earlier result.

An attached STEP takes priority for that footprint. Changing to a different footprint identity leaves the override on the original. Inspect the new variant before committing the board update.

### STEP surface previews · 2026-12-24

[IO-004 M8 contract and public references](013-m08.md). **Components** marks a surface preview and its placement count. Select the body or its row and open **Checks** for each placement's XYZ bounds in board millimetres. These meshes are visible and measurable from either side. Holes remain open. A closed shell in a surface model is still a preview. Missing models remain in the missing-only filter. Preview-only surfaces do not.

[M8A · IO-001/002/004/005](013-m08a.md) extends this workflow to footprints with multiple bodies. Click a visible body in PCB 3D or choose the component by reference. Open **3D Body…**. The selector identifies each occurrence by number, name and status. Its visible geometry highlights in the board view. The local preview isolates it, including hidden geometry. To find a transparent or coincident body, use the list. Change **Opacity** from 0 to 1 to see it fully. Intermediate opacity uses mesh-level blending, so intersecting translucent geometry can show depth artifacts.

**Show** controls inclusion in viewing, checks and exchange. Opacity affects rendering and picking only. A zero-opacity solid still participates in checks and STEP exchange. Hidden, missing and unsupported bodies never acquire substitute geometry. **Load STEP…** replaces the selected attachment at its current alignment, even if other occurrences use the same file. The selected XYZ adjustments and Reset affect that occurrence alone.

Switching occurrences keeps pending edits. **Apply to Footprint** commits the full draft to every instance of that footprint identity in one undo step. Escape or close discards the draft. After an override, the Revert checkbox explicitly targets the whole collection. Clear it before applying to keep the draft. The Component Editor saves edited occurrences together through its existing draft. CLI step-attach refuses a collection or a placement with visibility metadata or a missing declaration. Use the 3D Body editor for those repairs.

The CLI and MCP mechanical report counts fitted references, modeled references (including previews), solids by component, preview-only components, body occurrences and missing models separately. A component with mixed solids and previews contributes to both solid_components and components_with_previews. The partial_solid_components count identifies components with at least one solid and at least one excluded declaration. Only a component with previews and zero solids contributes to preview_only. Missing counts include partially modeled components. For fitted components, attachments counts unique embedded assets per footprint, declared_occurrences counts placements across instances, and body_occurrences includes geometry available for checks. The bodies array identifies each placement, asset index, visibility, opacity, disposition and transformed bounds where geometry exists. Hidden bounds are informational. Each preview lists its face count per occurrence. Height and separation warnings screen bounding boxes only. A preview gives no solid clearance assurance. STEP assembly export skips all preview occurrences and reports omitted references with counts. The viewer's body visibility toggle has no effect on export.

The existing pinned stepmesh 0.1.0 parser and face tessellator read a single shell-based surface item containing one open or closed shell of supported trimmed faces. The temporary topology adapter uses the dependency's internal Rust API. No dependency source is copied or changed. Preview tessellation requests 0.01 mm linear and 0.2 rad angular deflection in local coordinates before instance scaling. Every face must tessellate. Mixed surface and solid models, surface assemblies and unsupported surface definitions receive diagnostics. Geometric sets may supply construction points and curves. A surface or an unrecognized member in a set blocks the entire mesh and solid export for that asset. No capping or solid conversion is performed.
