"""Validate the Markdown inventory and build a local, offline parity report."""
import argparse
import base64
from collections import Counter
from datetime import date
from graphlib import CycleError, TopologicalSorter
import json
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
DOCS = ROOT / 'docs/parity'
HISTORY = DOCS / 'history'
STATUSES = 'Qualified Verified Implemented Partial Absent Unassessed Deferred'.split()
LINK = re.compile(r'\[([^]]+)\]\(([^)]+)\)')


def check(ok, message):
    if not ok:
        raise ValueError(message)


def links(text, directory=DOCS):
    result = []
    for label, href in LINK.findall(text):
        if not href.startswith('https://'):
            path, _, anchor = href.partition('#')
            target = (directory / path).resolve()
            check(target.is_relative_to(ROOT) and target.is_file(), f'Broken link: {href}')
            if anchor:
                headings = (s.lstrip('# ').lower() for s in target.read_text(encoding="utf-8").splitlines()
                            if s.startswith('#'))
                check(any(re.sub(r'[^\w -]', '', h).replace(' ', '-') == anchor
                          for h in headings), f'Unknown section: {href}')
            href = '../' + target.relative_to(ROOT).as_posix() + ('#' + anchor if anchor else '')
        result.append([label, href])
    return result


REGISTER = 'ID | State | Capability and evidence | User impact | Owner | Closure check'
OUTCOMES = 'Milestone | Acceptance scenario'
ROADMAP = 'ID | Task | Area | Class | Need | Size | Milestone | Prerequisites'
PLANS = ROOT / 'docs/plans'


def finding_rows(path, header):
    rows = {}
    active = found = False
    columns = header.split(' | ')
    for number, line in enumerate(path.read_text(encoding='utf-8').splitlines(), 1):
        line = line.strip()
        if not line:
            active = False
            continue
        cells = [cell.strip() for cell in line[1:-1].split('|')]
        if cells == columns:
            active = found = True
        elif not active:
            check(header == OUTCOMES or not re.match(r'^\|?\s*DC-\d+\s*\|', line), f'{path}:{number}: stray ID')
            continue
        where = f'{path.name}:{number}'
        check(line.startswith('|') and line.endswith('|') and len(cells) == len(columns)
              and all(cells), f'{where}: malformed row')
        if cells == columns or all(re.fullmatch(':?-{3,}:?', c) for c in cells):
            continue
        key = cells[0]
        if header != OUTCOMES:
            check(re.fullmatch(r'DC-[0-9]{3}', key), f'{where}: invalid ID {key}')
        check(key not in rows, f'{where}: duplicate {key}')
        rows[key] = cells[1:]
    check(found, f'{path}: missing table headed {header}')
    return rows


def findings(directory=PLANS):
    register = finding_rows(directory / 'deferred-capabilities.md', REGISTER)
    plan = directory / 'finding-roadmap.md'
    roadmap = finding_rows(plan, ROADMAP)
    outcomes = finding_rows(plan, OUTCOMES)
    for key, (state, *_) in register.items():
        check(state in ('Open', 'Verified'), f'{key}: invalid state {state}')
        check(state != 'Open' or key in roadmap, f'{key}: missing roadmap assignment')

    codes, sequence = set(), {}
    for milestone in outcomes:
        match = re.fullmatch(r'M(0[1-9]|[1-9][0-9]+) · \S.*', milestone)
        check(match, f'Invalid milestone {milestone}')
        check(match[1] not in codes, f'Duplicate milestone code M{match[1]}')
        codes.add(match[1])
        sequence[milestone] = int(match[1])

    result, order = {}, {}
    for key, (task, area, kind, need, size, milestone, requires) in roadmap.items():
        check(key in register and register[key][0] == 'Open', f'{key}: no open finding')
        check(area in ('PCB', 'Schematic', 'Drawings', 'Library', 'Rules', 'Desktop', 'Project',
                       'Manufacturing', 'Simulation'),
              f'{key}: invalid area {area}')
        check(kind in ('Fundamental', 'Usability', 'Advanced', 'Specialized', 'Verification'),
              f'{key}: invalid class {kind}')
        check(need in ('Required', 'Desirable', 'Post-1.0', 'Undecided'), f'{key}: invalid need {need}')
        check(size in ('Small', 'Medium', 'Large', 'Architectural'), f'{key}: invalid size {size}')
        check(milestone in outcomes, f'{key}: unknown milestone {milestone}')
        order[key] = sequence[milestone]
        deps = [] if requires == '-' else [d.strip() for d in requires.split(',')]
        check(len(set(deps)) == len(deps), f'{key}: duplicate prerequisite')
        _, evidence, impact, owner, closure = register[key]
        refs = links(evidence, directory)
        check(refs, f'{key}: missing evidence')
        title = LINK.sub(r'\1', evidence)
        if len(refs) == 1:
            refs[0][0] = title  # Keep trailing specification and review section IDs.
        refs += links(impact, directory) + links(owner, directory) + links(closure, directory)
        check(all(href.startswith('../') for _, href in refs), f'{key}: expected local evidence')
        result[key] = dict(id=key, task=task, title=title, area=area, kind=kind, need=need, size=size,
                           milestone=milestone, prerequisites=deps, evidence=refs,
                           impact=LINK.sub(r'\1', impact), owner=LINK.sub(r'\1', owner),
                           closure=LINK.sub(r'\1', closure))

    graph = TopologicalSorter()
    for key, row in result.items():
        for dep in row['prerequisites']:
            check(dep in register, f'{key}: unknown prerequisite {dep}')
            check(dep != key, f'{key}: self prerequisite')
            if dep in result:
                check(order[dep] <= order[key], f'{key}: later milestone prerequisite {dep}')
                check(row['need'] != 'Required' or result[dep]['need'] == 'Required',
                      f'{key}: Required gated by {dep}')
                graph.add(key, dep)
    try:
        graph.prepare()
    except CycleError as error:
        raise ValueError('Prerequisite cycle: ' + ' → '.join(error.args[1])) from error
    return [result[key] for key in sorted(result, key=lambda k: (order[k], k))]


def inventory():
    index = (DOCS / 'README.md').read_text(encoding="utf-8")
    topics = re.findall(r'^\| \[([^]]+)\]\(([^)]+\.md)\) \| ([A-Z]+) \|', index, re.M)
    check(topics and len({t[2] for t in topics}) == len(topics), 'Missing or duplicate prefixes')
    check({p.name for p in DOCS.glob('*.md')} == {'README.md', *(t[1] for t in topics)},
          'Topic files must match register')
    rows = {}
    for topic, file, prefix in topics:
        body = (DOCS / file).read_text(encoding="utf-8")
        links(body.split('## Tasks')[0])
        table = body.split('## Tasks')[1].strip().splitlines()[2:]
        check(table, f'No tasks in {file}')
        for line in table:
            cells = [cell.strip() for cell in line.strip('|').split('|')]
            check(len(cells) == 8 and all(cells), f'Bad row in {file}: {line}')
            task, source, scope, status, kind, design, interaction, note = cells
            key, name = task.split(' ', 1)
            check(re.fullmatch(prefix + r'-\d{3,}', key) and key not in rows, f'Invalid ID {key}')
            check(status in STATUSES and scope in ('Yes', 'No', 'Undecided'), key)
            check(status != 'Deferred' or scope == 'No', f'{key}: deferred scope')
            refs, proof, ui = map(links, (source, design, interaction))
            if status != 'Unassessed':
                check(refs and all(url.startswith('https://www.altium.com/documentation/')
                                   for _, url in refs), f'{key}: missing reference')
                date.fromisoformat(source.split()[-1])
            if status in ('Verified', 'Qualified'):
                check(proof and ui and any('verification/' in u or 'workflow-matrix.md' in u
                                           for _, u in ui), f'{key}: missing acceptance evidence')
            rows[key] = dict(topic=topic, name=name, scope=scope, status=status, kind=kind,
                             design=proof, interaction=ui, note=note, file=file)
    return rows


def readme_summary(rows, history):
    counts = Counter(row['status'] for row in rows.values())
    required = Counter(row['status'] for row in rows.values() if row['scope'] == 'Yes')
    table = '\n'.join(f'| {status} | {counts[status]} | {required[status]} |'
                      for status in STATUSES if counts[status])
    areas = len({row['topic'] for row in rows.values()})
    undecided = sum(row['scope'] == 'Undecided' for row in rows.values())
    latest = history[-1][0][:10]
    return f"""## Progress toward 1.0

The development branch tracks **{len(rows)} workflows in {areas} areas**. The [latest download](https://github.com/jcalcote/copperfold/releases/latest) may have fewer features. The latest audit snapshot is dated {latest}.

| Workflow status | All tracked | Required for 1.0 |
| --- | ---: | ---: |
{table}
| **Total** | **{len(rows)}** | **{sum(required.values())}** |

Verified means the recorded example passed its design and interaction checks. Scope is still open for {undecided} workflows. Counts cover the inventoried tasks only.

[Interactive dashboard](https://jcalcote.github.io/copperfold/progress/) · [Guide for Altium users](docs/for-altium-users.md) · [Roadmap](docs/plans/road-to-1.0.md) · [Workflow inventory](docs/parity/README.md)

Know a workflow that behaves differently? Choose **Report a discrepancy** on the dashboard or [open an issue](https://github.com/jcalcote/copperfold/issues/new) for a missing task."""


def sync_readme(rows, history, update):
    path = ROOT / 'README.md'
    before = path.read_text(encoding='utf-8')
    start, end = '<!-- parity:start -->', '<!-- parity:end -->'
    check(before.count(start) == before.count(end) == 1 and before.index(start) < before.index(end),
          'Missing or duplicate README parity markers')
    after = (before.split(start)[0] + start + '\n' + readme_summary(rows, history) +
             '\n' + end + before.split(end)[1])
    if update:
        path.write_text(after, encoding='utf-8')
    else:
        check(after == before, 'Stale README. Run python3 scripts/parity.py --update-readme')


def render(rows, history, open_findings, commit=None):
    # Keep the offline report and the public dashboard independent. Source and test links point to the audited revision.
    public = commit is not None
    if public:
        check(re.fullmatch('[0-9a-f]{40}', commit), 'Supply the full Git commit SHA')
    base = f'https://github.com/jcalcote/copperfold/blob/{commit}/' if public else '../'
    report = ROOT / ('target/pages/progress/index.html' if public else 'target/parity.html')
    report.parent.mkdir(parents=True, exist_ok=True)
    icon = (ROOT / 'apps/copperfold/assets/icons/copperfold-128.png').read_bytes()
    template = Path(__file__).with_suffix('.html').read_text(encoding='utf-8')
    template = template.replace('ICON_DATA', base64.b64encode(icon).decode('ascii'))
    template = template.replace('href="../docs/', f'href="{base}docs/')
    coverage = (ROOT / 'docs/specs/rule-coverage.md').read_text(encoding='utf-8')
    rules = re.findall(r'^\| ((?:PCB|SCH)\d+) \| ([^|]+) \| (Covered|Partial|Deferred|Gap) \| ([^|]+) \|$', coverage, re.M)
    check(len(rules) == 139, 'Review changed rule inventory before publishing')
    template = template.replace('/*RULES*/', json.dumps(rules).replace('<', r'\u003c'))
    data = json.dumps([rows, history, STATUSES, base, commit, open_findings]).replace('<', r'\u003c')
    report.write_text(template.replace('/*DATA*/', data), encoding='utf-8')
    print(f'{len(rows)} workflows · {len(history)} snapshots · {len(open_findings)} open findings · {report}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--snapshot', metavar='LABEL', help='record a dated audit once')
    parser.add_argument('--pages', metavar='COMMIT', help='also build the Pages dashboard')
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--update-readme', action='store_true')
    mode.add_argument('--check-readme', action='store_true')
    args = parser.parse_args()
    rows = inventory()
    open_findings = findings()
    current = {key: [r['scope'], r['status']] for key, r in rows.items()}
    history = []
    for path in sorted(HISTORY.glob('*.json')):
        saved = json.loads(path.read_text(encoding="utf-8"))
        missing = saved.keys() - rows.keys()
        check(not missing, f'Historical IDs removed: {sorted(missing)}')
        check(all(scope in ('Yes', 'No', 'Undecided') and status in STATUSES
                  for scope, status in saved.values()), f'Bad snapshot: {path}')
        history.append([path.stem, saved])
    if args.snapshot:
        label = args.snapshot
        check(re.fullmatch(r'\d{4}-\d\d-\d\d-[a-zA-Z0-9.-]+', label), 'Use YYYY-MM-DD-label')
        date.fromisoformat(label[:10])
        check(not history or label > history[-1][0], 'Choose a later snapshot label')
        with (HISTORY / (label + '.json')).open('x') as out:
            out.write('{\n' + ',\n'.join('  ' + json.dumps(k) + ': ' + json.dumps(current[k])
                                         for k in sorted(current)) + '\n}\n')
        history.append([label, current])
    if args.check_readme or args.update_readme or args.pages:
        sync_readme(rows, history, args.update_readme)
    render(rows, history, open_findings)
    if args.pages:
        render(rows, history, open_findings, args.pages)


if __name__ == '__main__':
    main()
