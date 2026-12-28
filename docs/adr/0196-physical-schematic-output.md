# 0196 · Separate page selection from name expansion

2026-12-27 · [M3](../specs/016-m03.md) · [Numbering](0195-sheet-numbering.md) · SCH-016, DOC-001/002, MFG-001

A source page can occur several times. A reader can require a separate drawing for each channel while retaining the same component markings or document number across drawings.

Select either logical sources or physical occurrences. Resolve the output set against stable design identities before rendering. Apply display choices independently to each member. Preserve literal fields, intentional blanks and common power connections. Recompute page destinations after selection and ordering. Old jobs retain logical behavior. A stale explicit choice requires review and cannot expand to all pages.

Keep the originating page separate from the preview cursor. Expose physical output directly in Print as well as in Output Jobs. Use individual destination links for portable PDF navigation. The reader does not have to execute a script or provide a vendor-specific menu. Never change a component identity, net name or board through a printing preference.
