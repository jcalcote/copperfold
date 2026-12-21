#!/usr/bin/env bash
# M10 project-owned controls. Run at repository root, outside any live session.
set -eu
git rev-parse HEAD
git ls-tree HEAD fixtures/power_io_routed fixtures/kicad_rules
(cd fixtures/power_io_routed && sha256sum -c SHA256SUMS)
python3 - <<'PY'
import sys, importlib.metadata as md
if not __debug__:
    raise SystemExit("Python assertions required")
print(sys.version)
for lib in ("gerbonara","shapely","pillow"):
    print(lib,md.version(lib))
PY
pdfinfo -v
cargo build --locked -p copperfold
cargo build --locked -p eda-engine --example qualification_reference --example release_reference --example cam_reference
cargo test --locked -p eda-engine release::tests --lib
cargo test --locked -p eda-engine --test registration --test cam --test drill_release --test electrical --test testpoints --test assembly_variants --test publishing --test output_containers --test vcs
python3 scripts/verify_registration.py
python3 scripts/verify_cam_reader.py
python3 scripts/verify_variant_release.py
python3 scripts/verify_prints.py
python3 scripts/smoke_ipc2581.py
python3 scripts/verify_qualification.py
if [[ ! -f "${IPC2581_XSD:-}" ]]; then
    echo "INCOMPLETE: set IPC2581_XSD to the archived Rev A schema in docs/specs/intelligent-exchange.md" >&2
    exit 2
fi
export IPC2581_XSD="$(realpath "$IPC2581_XSD")"
echo "e28a8f2a03af9598576cf894e9981e238a218743c902acfa6b1a444661ce8e04  $IPC2581_XSD" | sha256sum -c -
cargo test --locked -p eda-engine --test exchange -- --include-ignored
