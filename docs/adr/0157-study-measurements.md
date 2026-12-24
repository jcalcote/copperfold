# 0157. Keep analysis results and their coordinates together

2026-12-24 · [S9](../specs/012-s09.md) · [measurement identity](0156-probe-identity.md)

Use a separate outcome for each requested analysis. An AC input error must not displace a successful DC solution. A setup without an explicit group keeps the single-analysis path. DC curve tracing assembles ordered operating points, with the second parameter identifying a family member. Never append the second family to the end of the first curve.

Apply global parameter values and solver settings to a copy for the experiment. The physical value in the design and the purchasing data stay unchanged. The results of expressions depend on the waveform and its coordinates. Keep AC data complex until the user requests a projection. Retain actual sample positions for each waveform, including adaptive transient steps.

Use piecewise linear interpolation between adjacent samples for interval boundaries and threshold crossings. Duration weights determine averages and RMS. Display units cannot make incompatible quantities comparable. Only elapsed time can turn a cursor interval into a frequency. Report missing events, invalid operands and ambiguous coordinates rather than presenting a numerical result without physical meaning.
