# 0126 · Record check scope in local output manifests

2026-12-21 · [R13 B2 and B3](../specs/retro-13-outputs.md)

The [Altium output tutorial](https://www.altium.com/documentation/altium-designer/tutorial/output-documentation-project-release) includes DRC as a validation output and distinguishes generating files from releasing a project. Copperfold folders can run DRC, ERC, both or neither. A single success flag previously gave a clean ERC the same weight as board validation and treated warnings like errors.

Record the status of each executed check under `checks`, keyed by `drc` or `erc`. Use the release report's severity classification. The local summary gives errors precedence over warnings and requires a clean board check for `passed`. A clean local check alone establishes neither completeness of the manufacturing package nor release approval. Retain diagnostic files and keep tagged and managed release gates independent.

Keep legacy manifest readback. Absent check detail in older results supplies no evidence of which checks ran. Native project and job formats remain unchanged. Population warnings such as disabled paste remain separate from rule checks. Keep requested variant identity even when no stencil is emitted so that broken references are detectable.
