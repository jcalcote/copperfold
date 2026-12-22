"""Run with the same Gerbonara environment as verify_kicad_import.py."""
import unittest

from gerbonara.cad.kicad.sexp import parse_sexp
from verify_kicad_import import compare, laser_hits, verify_plated


class DrillComparison(unittest.TestCase):
    def test_process_swap_with_identical_combined_hits(self):
        board = parse_sexp("""(kicad_pcb
          (via (at 55 51) (drill 0.4) (layers F.Cu B.Cu))
          (via micro (at 58 51) (drill 0.15) (layers "B.Cu" "F.Cu")))""")
        source = list(laser_hits(board, (40, -60)))
        through = (400, 15000, 9000)
        laser = (150, 18000, 9000)
        plated = [through, laser]
        verify_plated(plated, [through], [laser], source)
        with self.assertRaisesRegex(ValueError, "Laser L1-L2"):
            verify_plated(plated, [laser], [through], source)

    def test_reversed_slot_and_tolerance(self):
        slot = (600, 1000, 2000, 1000, 3000)
        compare("slots", [slot], [(600, 1001, 3000, 1001, 2000)])
        with self.assertRaisesRegex(ValueError, "slots"):
            compare("slots", [slot], [(600, 1002, 3000, 1002, 2000)])


if __name__ == "__main__":
    unittest.main()
