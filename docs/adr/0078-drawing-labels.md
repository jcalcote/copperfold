# 0078 · View-local drawing titles and component captions

Accepted 2026-12-19 · [Technical documentation](../specs/technical-documentation.md#view-titles)

The same component can appear in several assembly views. Store view titles on drawing objects and key caption overrides by PCB component ID within each view. Keep new fields optional on read. Templates remove project-specific overrides. Resolve display text, side, source positions and scale when rendering. Manual offsets are paper distances from the view frame for titles and from the projected component for captions.

Use the vector publication path to shape and measure selectable labels. The editor composites these labels separately so dragging can preview a position or rotation without regenerating a PDF. Include the text once in printed output. Rebuild geometry on refresh and keep PCB legend and manufacturing data independent. Large assemblies need profiling for per-label texture cost.
