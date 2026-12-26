"""Negative controls for the rule-audit Cargo transcript reader."""
import unittest

if __package__:
    from .verify_rule_coverage import verify_observations
else:
    from verify_rule_coverage import verify_observations


class Observations(unittest.TestCase):
    heading = ("Running tests/wiring.rs (target/debug/deps/wiring)\n"
               "test contacts ... ok\n---- contacts stdout ----\n")
    rule = "ERC_PIN_CONFLICT"
    matrix = "pair_Input_Input:Warning,pair_Input_Passive:Fatal"

    def sample(self, *, fault=False, active=True, matrix=None):
        cells = self.matrix if matrix is None else matrix
        return (f"COPPERFOLD_CHECK ERC project sheet matrix={cells} "
                f"{self.rule if active else ''} | {self.rule if fault else ''}\n")

    def verify(self, text):
        verify_observations([(self.rule, "wiring", "contacts")], text)

    def test_nested_erc_cannot_supply_a_directive_control(self):
        nested = self.sample()
        checks = [(key, "wiring", "contacts") for key in (self.rule, "ERC_DIRECTIVE")]
        text = self.heading + self.sample(fault=True) + nested
        self.rule = "ERC_DIRECTIVE"
        text += self.sample(fault=True) + nested
        with self.assertRaises(SystemExit):
            verify_observations(checks, text)
        verify_observations(checks, text + self.sample())

    def test_matrix_control(self):
        for rule, before, after in [
            ("ERC_PIN_CONFLICT", self.matrix, self.matrix.replace("Fatal", "NoReport")),
            ("ERC_OUTPUT_CONFLICT", "", "pair_Output_PowerOutput:NoReport"),
        ]:
            with self.subTest(rule=rule):
                self.rule = rule
                fault = self.heading + self.sample(fault=True, matrix=before)
                self.verify(fault + self.sample(matrix=before))
                with self.assertRaisesRegex(SystemExit, "missing linked fault"):
                    self.verify(fault + self.sample(matrix=after))

    def test_unmatched_or_missing_samples(self):
        fault, control = self.sample(fault=True), self.sample()
        for name, text in {
            "no fault": control,
            "no control": fault,
            "disabled": fault + self.sample(active=False),
            "omitted": fault + "COPPERFOLD_CHECK ERC\n",
            "different project": fault + control.replace("project", "other"),
            "different document": fault + control.replace("sheet", "other"),
            "different test": fault + "---- other stdout ----\n" + control,
            "different target": fault + self.heading.replace("wiring", "other") + control,
        }.items():
            with self.subTest(name=name), self.assertRaises(SystemExit):
                self.verify(self.heading + text)


if __name__ == "__main__":
    unittest.main()
