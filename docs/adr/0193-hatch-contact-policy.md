# 0193. Preserve hatch contacts on existing boards

2026-12-27 · M10 · [Scope and references](../specs/015-m10.md) · [Patterned pours](0043-patterned-pours.md)

The old solver can leave a pad or via isolated in a hatch opening even when its connection style requests a connection. Changing the solver globally would change the metal in previously reviewed fabrication packages without an edit. A machine preference would make the same design produce different films on two computers.

Keep automatic links in the polygon definition. New native hatched pours use them by default. A previously saved hatch requires an explicit edit to enable them. Keep imported KiCad zone behavior distinct. Use a required native field so an older reader cannot silently discard the new behavior. Derive conductors from that definition on repour. Apply ordinary obstacle and isolation constraints to them. Check real retained copper separately from the user's intent. A net connected by a different track can still have a failed local contact.
