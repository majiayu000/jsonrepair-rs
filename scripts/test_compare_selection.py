"""Exercise the comparison entry point with no build or external adapter."""

import io
import unittest
from contextlib import redirect_stderr, redirect_stdout
from unittest.mock import patch

import compare_competitors as report


class AdapterSelectionTests(unittest.TestCase):
    def run_report(self, raw):
        argv = [
            "compare_competitors.py", "--adapters", raw,
            "--no-build-local", "--fail-on-difference",
        ]
        case = report.Case("one", "demo", "fixture", "{}", "{}", None)
        adapters = {
            name: report.Adapter(name, "fixture", lambda: (True, ""), lambda: [], lambda: "stub")
            for name in ("a", "b")
        }
        calls = []

        def result(adapter, item, timeout):
            calls.append(adapter.name)
            return report.Result(item, adapter.name, "exact", "")

        out, err = io.StringIO(), io.StringIO()
        with patch.object(report.sys, "argv", argv), \
                patch.object(report, "load_cases", return_value=[case]), \
                patch.object(report, "build_adapters", return_value=adapters), \
                patch.object(report, "run_case", side_effect=result), \
                redirect_stdout(out), redirect_stderr(err):
            code = report.main()
        return code, out.getvalue(), err.getvalue(), calls

    def test_empty_selection_cannot_pass_the_gate(self):
        for raw in ("", "  ", ", ,"):
            with self.subTest(raw=raw):
                code, out, err, calls = self.run_report(raw)
                self.assertEqual((code, out, calls), (2, "", []))
                self.assertIn("--adapters", err)

    def test_unknown_names_are_usage_errors(self):
        for raw, unknown in (("typo", "typo"), ("b, z, a, bad, z", "bad, z")):
            with self.subTest(raw=raw):
                code, out, err, calls = self.run_report(raw)
                self.assertEqual((code, out, calls), (2, "", []))
                self.assertEqual(err, f"compare_competitors.py: --adapters: unknown adapter(s): {unknown}\n")

    def test_duplicate_names_run_once_in_first_seen_order(self):
        code, out, err, calls = self.run_report(" b, a, , b, a ")
        self.assertEqual((code, err, calls), (0, "", ["b", "a"]))
        self.assertEqual(out.count("| `b` | 1 | 0 | 0 | 0 | 0 |"), 1)
        self.assertIn("| Case | Category | Source | `b` | `a` |", out)


if __name__ == "__main__":
    unittest.main()
