"""Roadmap validation and the handoff from an open to a verified finding."""
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

if __package__:
    from . import parity
else:
    import parity


class Findings(unittest.TestCase):
    first = 'DC-001 | One | PCB | Fundamental | Required | Small | M01 · Layout | -'
    second = 'DC-002 | Two | Rules | Verification | Required | Large | M02 · Check | DC-001'

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        (self.root / 'proof.md').write_text('# Test\n', encoding='utf-8')
        self.enterContext(patch.object(parity, 'ROOT', self.root))
        self.register = [f'{key} | Open | [Check](proof.md#test) | Impact | Owner | Retest'
                         for key in ('DC-001', 'DC-002')]

    def read(self, *rows):
        for name, header, records in [('deferred-capabilities', parity.REGISTER, self.register),
                                      ('finding-roadmap', parity.ROADMAP, rows)]:
            separator = ' | '.join('---' for _ in header.split('|'))
            table = ''.join(f'| {row} |\n' for row in [header, separator, *records])
            if header == parity.ROADMAP:
                table += ('\n| Milestone | Acceptance scenario |\n| --- | --- |\n'
                          '| M01 · Layout | Route |\n| M02 · Check | Review |\n'
                          '| M03 · Layout | Revise |\n')
            (self.root / f'{name}.md').write_text(table, encoding='utf-8')
        return parity.findings(self.root)

    def test_closure(self):
        before = self.read(self.second, self.first)
        self.assertEqual([row['id'] for row in before], ['DC-001', 'DC-002'])
        self.assertEqual(before[1]['evidence'], [['Check', '../proof.md#test']])
        self.register[0] = self.register[0].replace('Open', 'Verified')
        with self.assertRaisesRegex(ValueError, 'no open finding'):
            self.read(self.first, self.second)
        self.assertEqual(self.read(self.second), before[1:])
        self.register[1] = self.register[1].replace('Open', 'Verified')
        self.assertEqual(self.read(), [])

    def test_bad_register(self):
        for old, new, error in [('DC-001', 'DC-002', 'duplicate'), ('DC-001', 'DC-1', 'invalid ID'),
                                ('Open', 'Closed', 'invalid state'), ('proof.md', 'bad.md', 'Broken link'),
                                ('#test', '#oops', 'Unknown section')]:
            with self.subTest(new=new), self.assertRaisesRegex(ValueError, error):
                original = self.register[0]
                self.register[0] = original.replace(old, new)
                try:
                    self.read(self.first, self.second)
                finally:
                    self.register[0] = original

    def test_bad_planning(self):
        for old, new, error in [
            ('DC-002', 'DC-001', 'duplicate'), ('DC-002', 'DC-02', 'invalid ID'),
            ('Two', '', 'malformed'), ('Rules', 'Rule', 'invalid area'),
            ('Verification', 'UX', 'invalid class'), ('Required', 'Maybe', 'invalid need'),
            ('Large', 'XL', 'invalid size'), ('M02', 'M99', 'unknown milestone'),
            ('M02', 'M01', 'unknown milestone'), ('DC-001', 'DC-009', 'unknown'),
            ('DC-001', 'DC-001, DC-001', 'duplicate prerequisite'), ('DC-001', 'DC-002', 'self'),
        ]:
            with self.subTest(new=new), self.assertRaisesRegex(ValueError, error):
                self.read(self.first, self.second.replace(old, new))
        with self.assertRaisesRegex(ValueError, 'missing roadmap'):
            self.read(self.second)
        with self.assertRaisesRegex(ValueError, 'no open finding'):
            self.read(self.first, self.second, self.first.replace('DC-001', 'DC-003'))
        with self.assertRaisesRegex(ValueError, 'Required gated'):
            self.read(self.first.replace('Required', 'Undecided'), self.second)
        with self.assertRaisesRegex(ValueError, 'later milestone'):
            self.read(self.first.replace('M01', 'M03'), self.second)
        same = self.second.replace('M02 · Check', 'M01 · Layout')
        self.assertEqual(len(self.read(self.first, same)), 2)
        with self.assertRaisesRegex(ValueError, 'cycle'):
            self.read(self.first[:-1] + 'DC-002', same)


if __name__ == '__main__':
    unittest.main()
