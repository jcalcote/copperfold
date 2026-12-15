#!/usr/bin/env python3
"""Probe Copperfold's normal import paths against an installed KiCad library."""
import argparse
from contextlib import nullcontext
from collections import Counter
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
# The KiCad editor writes one top-level symbol per tab-indented block. Keep
# those blocks verbatim, including nested units, and include inherited parents.
SYMBOL = re.compile(r'^\t\(symbol "([^"\n]+)"\n.*?^\t\)$', re.M | re.S)
FOOTPRINT = re.compile(r'^\t\t\(property "Footprint" "([^"\n]*)"', re.M)
PARENT = re.compile(r'^\t\t\(extends "([^"\n]+)"\)', re.M)


def candidates(library):
    text = library.read_text()
    matches = list(SYMBOL.finditer(text))
    if len(matches) != text.count('\n\t(symbol '):
        raise ValueError(f'Unexpected symbol library layout in {library}')
    blocks = {m[1]: m[0] for m in matches}
    header = text[:matches[0].start()] if matches else ''
    for name in sorted(blocks, key=lambda n: hashlib.sha256(n.encode()).digest()):
        chain = []
        current = name
        footprint = None
        while True:
            if current in chain:
                raise ValueError(f'Cyclic inheritance at {current}')
            chain.append(current)
            block = blocks[current]
            field = FOOTPRINT.search(block)
            if footprint is None and field:
                footprint = field[1]
            parent = PARENT.search(block)
            if not parent:
                break
            current = parent[1]
        yield name, footprint, current, header + '\n'.join(blocks[n] for n in reversed(chain)) + '\n)\n'


def check(binary, project, package, name, ref, library, footprints, previews=None):
    symbol_file = package / 'part.kicad_sym'
    symbol_file.write_text(library)
    group, pattern = ref.split(':', 1)
    fp = footprints / (group + '.pretty') / (pattern + '.kicad_mod')
    if not fp.is_file():
        return 'missing footprint', ref
    shutil.copyfile(fp, package / 'part.kicad_mod')
    args = [str(binary), 'cli', str(project)]
    for action in ['library-preview', 'library-import']:
        result = subprocess.run(args + [action, 'kicad', str(package), name],
                                capture_output=True, text=True, timeout=90)
        if result.returncode:
            return action, result.stderr.strip().removeprefix('Error: ')
        reply = json.loads(result.stdout)
        if action == 'library-preview':
            if not reply['symbol']['pins'] or not reply['footprint']['pads']:
                raise ValueError(f'Empty successful preview for {name}')
            if previews is not None:
                for symbol in [reply['symbol'], *reply.get('other_units', [])]:
                    previews.write(json.dumps(symbol) + '\n')
        elif reply['error_code'] is not None:
            raise ValueError(reply['error_message'])
    return 'imported', ''


def compare_reports(previous, current):
    def read(path):
        with path.open() as f:
            return {(r["library"], r["symbol"], r["footprint"]): r["status"]
                    for line in f if (r := json.loads(line))}
    before, after = read(previous), read(current)
    if before.keys() != after.keys():
        raise SystemExit("Samples differ. Compare reports from the same libraries and sample size.")
    recovered = [k for k in after if before[k] != "imported" and after[k] == "imported"]
    lost = [k for k in after if before[k] == "imported" and after[k] != "imported"]
    print(f"Recovered {len(recovered)} previously rejected parts. Regressions: {len(lost)}.")
    if lost:
        raise SystemExit("\n".join(f"Regression: {lib}:{part} ({fp})" for lib, part, fp in lost))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--kicad', type=Path, default=Path('/usr/share/kicad'))
    parser.add_argument('--binary', type=Path, default=ROOT / 'target/debug/copperfold')
    parser.add_argument('--per-library', type=int, default=2)
    parser.add_argument('--report', required=True, type=Path, help='Write one JSON record per sampled device')
    parser.add_argument('--compare', type=Path, help='Fail if a previously importable device regresses in the same sample')
    parser.add_argument('--previews', type=Path, help='Optional local JSONL of preview symbols for rendering tests')
    args = parser.parse_args()
    if args.previews and args.previews.resolve() in {p.resolve() for p in (args.report, args.compare) if p}:
        parser.error('Use a separate preview file')
    if args.compare and args.report.resolve() == args.compare.resolve():
        parser.error('Use different paths for the new and comparison reports')
    libraries = sorted((args.kicad / 'symbols').glob('*.kicad_sym'))
    if not libraries or args.per_library < 1:
        parser.error('Expected installed symbol libraries and a positive sample size')
    counts = Counter()
    empty = []
    with (tempfile.TemporaryDirectory() as tmp, args.report.open('w') as out,
          (args.previews.open('w') if args.previews else nullcontext()) as previews):
        for lib in libraries:
            roots = set()
            for name, ref, root, symbol in candidates(lib):
                if not ref or root in roots:
                    continue
                roots.add(root)
                with tempfile.TemporaryDirectory(dir=tmp) as sample:
                    package = Path(sample) / 'package'
                    package.mkdir()
                    board = Path(sample) / 'board'
                    shutil.copytree(ROOT / 'fixtures/power_io_routed', board)
                    status, reason = check(args.binary.resolve(), board / 'power_io.edaproj',
                                           package, name, ref, symbol, args.kicad / 'footprints', previews)
                out.write(json.dumps(dict(library=lib.stem, symbol=name, footprint=ref,
                                          status=status, detail=reason)) + '\n')
                counts[status] += 1
                if len(roots) == args.per_library:
                    break
            if not roots:
                empty.append(lib.stem)
    print(json.dumps(dict(libraries=len(libraries), no_assigned_footprint=empty, counts=counts), indent=2))
    if args.compare:
        compare_reports(args.compare, args.report)


if __name__ == '__main__':
    main()
