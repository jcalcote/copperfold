# 0103 · Keep supporting documents and presentation order in the project

Accepted 2026-12-21 · [R02b4](../specs/retro-02-membership.md) · [native files](../specs/native-files.md)

A designer may include a PDF, notes or a spreadsheet with a board and open the supporting file in another application. The project must travel without the original source folder. A user may also reorder rows for convenient access. Sorting a document list that drives hierarchy, primary sheet selection or output order would change engineering results.

Record attachments with stable IDs and relative paths in the manifest. Keep the presentation order separate from native document identity and electrical order. Old projects without this information use their existing order. Missing supporting documents can be repaired or excluded while the design remains usable. Continue enforcing the required presence of native design documents. Opening a project must never invoke an external viewer.

A membership operation involving existing files is an explicit save boundary. Resolve pending edits first. Stage file changes and publish the manifest with recovery information before acknowledging completion. Resolve interrupted work under ownership before new edits. Keep uncertain files for recovery. Exclusion retains local bytes. Explicit deletion is confined to the reviewed project-owned file. The original of a copied file belongs to its previous owner.

The desktop offers external opening for recognized document types on deliberate request. The viewer controls editing and saving of the attachment. External edits do not participate in design undo or the native document history. An unrecognized format can be kept with the project without becoming an editable design.
