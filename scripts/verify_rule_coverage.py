"""Offline inventory guard. Rust scenario tests remain the behavioral check."""
from pathlib import Path
import re
import argparse
import subprocess

ROOT = Path(__file__).resolve().parents[1]
ENGINE = ROOT / "crates/eda-engine/src"
MODEL = ROOT / "crates/eda-model/src"
MATRIX = ROOT / "docs/specs/rule-coverage.md"


def read(path):
    return path.read_text(encoding="utf-8")


def require(condition, message):
    if not condition:
        raise SystemExit(f"Rule coverage: {message}")


def compare(label, actual, expected):
    require(actual == expected,
            f"{label} changed. Review the matrix and tests. "
            f"Added {sorted(actual-expected)}, missing {sorted(expected-actual)}")


def inventory():
    """Read top-level members of the rustfmt-formatted declarations we audit."""
    groups = {
        MODEL / "pcb.rs": "PadFaces Board Pcb BoardGraphic GraphicMaterial PcbPad Track Via Zone Layer MountingHole Polygon",
        MODEL / "stack.rs": "StackDetails StackLayer ViaType",
        MODEL / "routing.rs": "NetClass Policy Rule Profile Build",
        MODEL / "schematic.rs": "Schematic Footprint FootprintDetails FootprintPad PadShape Aperture FootprintKeepout ElectricalType PortDirection",
        MODEL / "rules.rs": "RuleSettings",
        ENGINE / "geometry.rs": "Shape Copper",
        ENGINE / "export.rs": "Item",
        ENGINE / "artwork.rs": "Artwork Region",
    }
    for file, names in groups.items():
        for name in names.split():
            body = re.search(rf"^(?:pub(?:\(crate\))? )?(?:struct|enum) {name} \{{\n(.*?)^\}}", read(file), re.M | re.S)
            require(body, f"missing declaration {name}")
            fields = re.findall(r"^    (?:pub )?(\w+)\b", body[1], re.M)
            require(fields, f"no members in {name}")
            yield name, fields


def check_faults(tests):
    """Exercise just the mapped tests, including the pour unit test."""
    command = ["cargo", "test", "--locked", "-p", "eda-engine", "--features", "rule-audit", "--lib"]
    for target in sorted({m for _, m, _ in tests if m != "pours"}):
        command.extend(["--test", target])
    names = {f"pours::{name}" if module == "pours" else name for _, module, name in tests}
    command.extend(["--", "--show-output", "--exact", *sorted(names)])
    run = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                         encoding="utf-8", cwd=ROOT)
    if run.returncode:
        print(run.stdout)
        raise SystemExit(run.returncode)
    verify_observations(tests, run.stdout)


def verify_observations(tests, output):
    known = {key for key, _, _ in tests}
    # Validate Project emits a nested ERC reading before its own scope checks.
    # Pair adjacent calls of the same phase, never scope checks with ordinary ERC.
    scope_rules = {"ERC_COMPILE_MASK", "ERC_MASK_SCOPE", "ERC_DIRECTIVE"}
    readings = {}
    passed = set()
    target = case = None
    for line in output.splitlines():
        if line.lstrip().startswith("Running "):
            path = line.split()[1].replace(chr(92), "/")
            target = Path(path).stem if path.startswith("tests/") else None
            case = None
        elif match := re.fullmatch(r"test (\S+) \.\.\. ok", line):
            passed.add((target, match[1]))
        elif line.startswith("---- ") and line.endswith(" stdout ----"):
            case = (target, line.split()[1])
        elif case and line.startswith("COPPERFOLD_CHECK "):
            fields = line.split()
            require(len(fields) >= 6 and fields.count("|") == 1 and fields.index("|") >= 5
                    and fields[4].startswith("matrix="),
                    f"invalid observation in {case}")
            _, domain, project, document, matrix, *rules = fields
            boundary = rules.index("|")
            active, findings = set(rules[:boundary]), set(rules[boundary + 1:])
            unexpected = {k for k in active | findings if k not in known or k[:3] != domain}
            require(not unexpected, f"unknown observations in {case}: {sorted(unexpected)}")
            readings.setdefault((case, domain, bool(active & scope_rules)), []).append(
                ((project, document), matrix, active, findings))
    missing = []
    for key, module, name in tests:
        case = (None, f"pours::{name}") if module == "pours" else (module, name)
        samples = readings.get((case, key[:3], key in scope_rules), [])
        # Require consecutive checks of one design, with this predicate available
        # in both. A second test or an omitted predicate cannot provide a control.
        matrix_sensitive = key in {"ERC_PIN_CONFLICT", "ERC_OUTPUT_CONFLICT"}
        if case not in passed or not any(
                a == b and key in enabled and key in other and (key in before) != (key in after)
                and (not matrix_sensitive or left == right)
                for (a, left, enabled, before), (b, right, other, after)
                in zip(samples, samples[1:])):
            missing.append(f"{key} in {module}::{name}")
    require(not missing, "missing linked fault and active control: " + ", ".join(missing))
    print(f"{len(tests)} linked fault and active control pairs observed")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--exercise", action="store_true", help="run instrumented local fault scenarios")
    args = parser.parse_args()
    text = read(MATRIX)
    rows = dict(re.findall(r"^\| `(\w+)` \| `([\w ]+)` \|", text, re.M))
    for name, fields in inventory():
        compare(name, set(fields), set(rows.get(name, "").split()))

    for category, count in [("PCB", 65), ("SCH", 74)]:
        entries = re.findall(rf"^\| {category}(\d+) \| [^|]+ \| (Covered|Partial|Gap|Deferred) \| [^|\n]+ \|$", text, re.M)
        require(sorted(int(i) for i, _ in entries) == list(range(1, count + 1)),
                f"missing, duplicate or unclassified {category} reference row")

    ids = re.compile(r'"((?:ERC|DRC)_[A-Z0-9_]+)"')
    files = (file for file in ENGINE.rglob("*.rs") if file != ENGINE / "reporting.rs")
    found = {key for file in files for key in ids.findall(read(file))}
    registry = read(ENGINE / "reporting.rs")
    erc, reporting = registry.split("pub enum ReportMode", 1)
    modes, drc = reporting.split("pub const DRC_RULES", 1)
    drc, availability = drc.split("];", 1)
    registered = ids.findall(erc + drc)
    # The registry itself must not act as evidence of a producer.
    found.update(ids.findall(modes + availability))
    compare("registry", found, set(registered))
    require(len(set(registered)) == len(registered), "duplicate registered rule")
    tests = re.findall(r"^\| `((?:ERC|DRC)_\w+)` \| `(\w+)::(\w+)` \|", text, re.M)
    compare("scenario links", found, {t[0] for t in tests})
    require(len(set(tests)) == len(tests), "duplicate scenario link")
    for key, module, test in tests:
        file = ENGINE.parent / "tests" / f"{module}.rs"
        if module == "pours":
            file = ENGINE / "pours.rs"
        case = re.search(rf"^#\[test\]\nfn {test}\(\) \{{(.*?)^\}}", read(file), re.M | re.S)
        require(case and key in ids.findall(case[1]), f"{key} needs a live scenario in {module}::{test}")
    if args.exercise:
        check_faults(tests)
    print(f"{len(found)} engine identifiers, {len(tests)} scenario links, 139 reference entries")


if __name__ == "__main__":
    main()
