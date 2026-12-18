"""Validate the Markdown inventory and build a local, offline parity report."""
import argparse
from datetime import date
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


def links(text):
    result = []
    for label, href in LINK.findall(text):
        if not href.startswith('https://'):
            path, _, anchor = href.partition('#')
            target = (DOCS / path).resolve()
            check(target.is_relative_to(ROOT) and target.is_file(), f'Broken link: {href}')
            if anchor:
                headings = (s.lstrip('# ').lower() for s in target.read_text().splitlines()
                            if s.startswith('#'))
                check(any(re.sub(r'[^\w -]', '', h).replace(' ', '-') == anchor
                          for h in headings), f'Unknown section: {href}')
            href = '../' + target.relative_to(ROOT).as_posix() + ('#' + anchor if anchor else '')
        result.append([label, href])
    return result


def inventory():
    index = (DOCS / 'README.md').read_text()
    topics = re.findall(r'^\| \[([^]]+)\]\(([^)]+\.md)\) \| ([A-Z]+) \|', index, re.M)
    check(topics and len({t[2] for t in topics}) == len(topics), 'Missing or duplicate prefixes')
    check({p.name for p in DOCS.glob('*.md')} == {'README.md', *(t[1] for t in topics)},
          'Topic files must match register')
    rows = {}
    for topic, file, prefix in topics:
        body = (DOCS / file).read_text()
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
                             source=refs, design=proof, interaction=ui, note=note, file=file)
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--snapshot', metavar='LABEL', help='record a dated audit once')
    args = parser.parse_args()
    rows = inventory()
    current = {key: [r['scope'], r['status']] for key, r in rows.items()}
    history = []
    for path in sorted(HISTORY.glob('*.json')):
        saved = json.loads(path.read_text())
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
    report = ROOT / 'target/parity.html'
    report.parent.mkdir(exist_ok=True)
    data = json.dumps([rows, history, STATUSES]).replace('<', r'\u003c')
    template = Path(__file__).with_suffix('.html').read_text()
    report.write_text(template.replace('/*DATA*/', data))
    print(f'{len(rows)} workflows · {len(history)} snapshots · {report}')


if __name__ == '__main__':
    main()
