"""Opt-in live V8 replay with negative controls. Run python3 scripts/test_smoke_visual.py."""
from itertools import permutations
import json
from pathlib import Path
import signal
import subprocess
import sys
import time
import unittest
from unittest.mock import Mock, patch

from PIL import Image

import smoke_visual as smoke


class Visual(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.out = smoke.main()

    def frame(self, name):
        with Image.open(self.out / (name + '.png')) as im:
            return im.copy()

    def check_cleanup(self, out):
        info = json.loads((out / 'manifest.json').read_text())
        self.assertTrue(info['fixture_unchanged'])
        self.assertFalse(Path(info['environment']['HOME']).exists())
        for pid in [info['server_pid'], *info['desktop_pids'], *info['driver_pids']]:
            self.assertFalse(Path(f'/proc/{pid}').exists())
        return info

    def test_success_cleanup(self):
        info = self.check_cleanup(self.out)
        self.assertEqual(len(info['frames']), 17)
        self.assertNotIn('failure', info)

    def test_startup_failure(self):
        with patch.object(smoke, 'BINARY', Path('/usr/bin/false')), patch('builtins.print') as logged:
            with self.assertRaisesRegex(RuntimeError, 'desktop exited'):
                smoke.main()
        info = self.check_cleanup(logged.call_args_list[0].args[0])
        self.assertIn('desktop exited', info['failure'])

    def test_sigterm_cleanup(self):
        with subprocess.Popen([sys.executable, smoke.__file__], stdout=subprocess.PIPE,
                              text=True) as proc:
            try:
                out = Path(proc.stdout.readline().strip())
                deadline = time.monotonic() + 20
                while not (out/'welcome.png').is_file():
                    self.assertIsNone(proc.poll())
                    self.assertLess(time.monotonic(), deadline)
                    time.sleep(.02)
                proc.terminate()
                self.assertEqual(proc.wait(timeout=12), 143)
            finally:
                if proc.poll() is None:
                    proc.terminate()
        self.assertIn('SystemExit(143)', self.check_cleanup(out)['failure'])

    def test_blank(self):
        for color in ('white', 'black'):
            with self.assertRaisesRegex(RuntimeError, 'New Project'):
                smoke.commands(Image.new('RGB', smoke.SIZE, color))

    def test_stale_or_misplaced_create(self):
        start = self.frame('welcome')
        shifted = start.copy()
        shifted.paste(self.frame('create').crop((158, 136, 1120, 666)), (158, 260))
        for bad in (start, shifted):
            ui = Mock()
            ui.grab.side_effect = [start, bad]
            with self.assertRaisesRegex(RuntimeError, 'local location'):
                smoke.welcome(ui)

    def test_stale_sibling(self):
        ui = Mock()
        frames = [self.frame(n) for n in ('projects', 'dirty', 'sibling', 'held', 'drag-cancel',
                                         'return-dirty', 'undo')]
        for frame in (frames[2], frames[4]):
            frame.paste(frames[1].crop(smoke.PAPER), smoke.PAPER)
        ui.grab.side_effect = frames
        with self.assertRaisesRegex(RuntimeError, 'stale dirty canvas'):
            smoke.editing(ui)

    def test_missing_guide(self):
        ui = Mock()
        ui.grab.side_effect = [self.frame(n) for n in ('projects', 'dirty', 'sibling', 'sibling')]
        with self.assertRaisesRegex(RuntimeError, 'missing guide'):
            smoke.editing(ui)

    def test_erased_panel_body(self):
        for name in ('properties', 'components', 'manufacturer', 'offline'):
            im = self.frame(name)
            im.paste((63, 63, 63), (975, 79, 1240, 740))
            with self.assertRaises(RuntimeError):
                smoke.panel(im, name)

    def test_stale_panel(self):
        for actual, expected in permutations(('properties', 'components', 'manufacturer', 'offline'), 2):
            with self.subTest(actual=actual, expected=expected), self.assertRaises(RuntimeError):
                smoke.panel(self.frame(actual), expected)


if __name__ == '__main__':
    signal.signal(signal.SIGTERM, smoke.terminate)
    unittest.main()
