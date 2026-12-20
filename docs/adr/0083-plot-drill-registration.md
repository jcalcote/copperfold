# 0083. Share a physical registration within each fabrication setup

Accepted 2026-12-20 · [M3](../specs/plot-drill-setup.md) · [Job containers](0082-output-job-containers.md)

A plot can be legible and still be useless with a drill program from another origin. Altium's [fabrication documentation](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/fabrication-data) recommends matching origins and precision. Couple the unit, effective coordinate grid and origin for Gerber and NC in each logical job. Keep manual PCB exports separate. Expose the coupled settings and identify the registration in each run. A changed origin cannot repair already generated files. Users must regenerate companion outputs.

Gerber X2 syntax and NC precision need different field widths. Round once on the effective grid, then encode that result in the target syntax. Refuse a vanished feature even if every point moved less than half a grid interval. This is a geometry check with a bounded scope, independent of board DRC and fabricator process limits.

Retain named foil identity across stack changes. Recompute physical layer and drill-pair ordinals at generation. A user who selected all copper should receive new copper. Expanding an intentional subset can disclose unintended information and must be avoided. A partial inspection set cannot authorize a full fabrication release.
