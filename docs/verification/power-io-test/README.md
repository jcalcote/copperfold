# Power IO probe and inspection workflows

## Linux desktop verification, 2026-12-03

On a disposable copy of the routed Power IO board, opened the PCB and chose Tools → Testpoint Manager. Assign Listed on the fabrication top face assigned points on seven of seven nets. Selected +5 V and located the assigned J2-1 pad in the PCB. Switched to the assembly bottom face and assigned six of seven nets. LED_A has no eligible bottom-side site. Save All persisted the assignments. Enabled both testpoint CSVs in the fabrication OutJob and generated the package through the desktop. The CSVs contained seven top entries and six bottom entries. Both listed J2-1 at (45.999999, 23.000000) mm.

![Linux desktop after fabrication assignment](testpoint-manager.png)

Engine regression coverage exercises inaccessible sites, scoped clearing, tentative edits with unknown IDs, native PCB round trips, and explicit component-side access for TP2-1. Physical probe clearance to assembled bodies and fixture qualification remain open.

## Selection queries

Reopened the saved routed board in a fresh Linux desktop session. In Panels → PCB Filter, applied and favorited `IsFabTestpoint`. List Matches selected seven physical lands and opened PCB List on the selected set. The entries agreed with the fabrication CSV. In SCH Filter, the Connectors helper populated `IsPart And Designator Like 'J*'`. Applying it highlighted J1, J2 and J3 together. The automated engine regression additionally compares through-hole predicates, existence on a layer versus ownership, dimensional comparisons, boolean precedence, stage-specific flags and syntax errors.

![Seven listed fabrication points in the routed PCB](probe-list.png)
