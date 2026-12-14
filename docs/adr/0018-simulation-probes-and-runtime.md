# 0018. Ship a batch solver and keep probes in the experiment

Accepted 2026-12-14. Updates the installation decision in [0017](0017-scoped-simulation.md). See the [simulation contract](../specs/simulation.md).

Use a private ngspice executable so the packaged desktop can run its example offline. An explicit COPPERFOLD_NGSPICE override takes precedence, then the solver beside the application under simulation/, then PATH. Keep all three clients on the same engine path. The solver remains a separate process with its own terms.

Build the target-native solver with `bash scripts/build_ngspice.sh target/solver` before `python scripts/package_preview.py --smoke`. The build pins the [Debian ngspice 47 source](https://deb.debian.org/debian/pool/main/n/ngspice/) by digest, omits optional model runtimes and removes an unavailable enum fallback in the non-XSPICE build. Include the matching source archive, reproducible patch instructions in the build script, COPYING and acknowledgments alongside the solver. See also the [ngspice licensing notes](https://ngspice.sourceforge.io/docs/ngspice-45-manual.pdf#page=745). Require an extracted Power IO sweep without a PATH solver or override during packaging.

Store explicit probe anchors and physical pin selections in the .edasim experiment. A sense source belongs only to the solver deck. This avoids electrical edits, new ECO rows or file format changes to the design when measuring a circuit. Existing experiments can select nets without graphical anchors. Moved or replaced objects may require probe placement again.
