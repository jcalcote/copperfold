# 0064 · Keep land sizing policy and applied copper together

Accepted 2026-12-18

The [Altium IPC wizard](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint) uses component dimensions and tolerances and warns that modifications can affect compliance. Reviewed 2026-12-18. Copperfold implements a limited, independently calculated subset for chip passives and SOICs. It makes no compliance or dimensional parity claim.

Keep an optional calculation policy in the project-owned physical recipe. Its absence preserves the manual recipe's serialization and deterministic key. Store density, process tolerances and any explicit override with the measured inputs. Preserve the manual dimensions for switching back. Keep generated pads, artwork and terminal centers frozen. Never recalculate a board during load. A future change to this algorithm must distinguish generator revisions.

Require explicit limits for every dimension used by the equations. Use the complete input range for each root-sum-square term. Round toward more copper to integer micrometres and keep the outside span and inside gap even. A manual override fixes the four applied dimensions as a group while the recommendation continues to respond to measurements. Always show override status, including after a density change. Retain ordinary geometry checks and ECO transfer.

The [specification](../specs/parametric-packaging.md#calculated-surface-lands--p2) defines scope, public references, worked results and differences from Altium. Extension depends on independent examples for each additional termination geometry.
