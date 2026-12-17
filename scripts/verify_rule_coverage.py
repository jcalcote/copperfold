"""Offline inventory guard. Rust scenario tests remain the behavioral check."""
from pathlib import Path
import re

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
        MODEL / "pcb.rs": "Board Pcb BoardGraphic GraphicMaterial PcbPad Track Via Zone Layer MountingHole Polygon",
        MODEL / "stack.rs": "StackLayer ViaType",
        MODEL / "routing.rs": "NetClass Policy Rule Profile Build",
        MODEL / "schematic.rs": "Schematic Footprint FootprintDetails FootprintPad PadShape Aperture FootprintKeepout ElectricalType PortDirection",
        MODEL / "rules.rs": "RuleSettings",
        ENGINE / "geometry.rs": "Shape Copper",
        ENGINE / "export.rs": "Item",
        ENGINE / "artwork.rs": "Artwork Region",
    }
    for file, names in groups.items():
        for name in names.split():
            body = re.search(rf"^(?:pub )?(?:struct|enum) {name} \{{\n(.*?)^\}}", read(file), re.M | re.S)
            require(body, f"missing declaration {name}")
            fields = re.findall(r"^    (?:pub )?(\w+)\b", body[1], re.M)
            require(fields, f"no members in {name}")
            yield name, fields


def main():
    text = read(MATRIX)
    rows = dict(re.findall(r"^\| `(\w+)` \| `([\w ]+)` \|", text, re.M))
    for name, fields in inventory():
        compare(name, set(fields), set(rows.get(name, "").split()))

    for category, count in [("PCB", 65), ("SCH", 74)]:
        entries = re.findall(rf"^\| {category}(\d+) \| [^|]+ \| (Covered|Partial|Gap|Deferred) \| [^|\n]+ \|$", text, re.M)
        require(sorted(int(i) for i, _ in entries) == list(range(1, count + 1)),
                f"missing, duplicate or unclassified {category} reference row")

    ids = re.compile(r'"((?:ERC|DRC)_[A-Z0-9_]+)"')
    files = [ENGINE / "checks.rs", ENGINE / "hierarchy.rs", *(ENGINE / "checks").rglob("*.rs")]
    found = {key for file in files for key in ids.findall(read(file))}
    registry = read(ENGINE / "reporting.rs")
    registered = ids.findall(registry.split("pub enum ReportMode")[0] +
                              registry.split("pub const DRC_RULES")[1].split("];")[0])
    compare("registry", found, set(registered))
    require(len(set(registered)) == len(registered), "duplicate registered rule")
    tests = re.findall(r"^\| `((?:ERC|DRC)_\w+)` \| `(\w+)::(\w+)` \|", text, re.M)
    compare("scenario links", found, {t[0] for t in tests})
    for key, module, test in tests:
        file = ENGINE.parent / "tests" / f"{module}.rs"
        case = re.search(rf"^#\[test\]\nfn {test}\(\) \{{(.*?)^\}}", read(file), re.M | re.S)
        require(case and key in ids.findall(case[1]), f"{key} needs a live scenario in {module}::{test}")
    print(f"{len(found)} engine identifiers, {len(tests)} scenario links, 139 reference entries")


if __name__ == "__main__":
    main()
